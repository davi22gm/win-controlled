//! Lê os controles do Windows e avisa quando um dispositivo entra ou sai.
//!
//! Um controle é uma interface HID de joystick ou gamepad. O aparelho físico é o
//! ancestral mais alto dela com o mesmo "container": é dele o nome mostrado.
//! Nada é enviado ao controle.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{ffi::c_void, io};

use async_channel::Sender;
use wc_core::{Controller, Controllers, controller::connection};
use windows::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_IDW,
                CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
                CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL,
                CM_Locate_DevNodeW, CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
                CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification,
                CM_Unregister_Notification, CR_SUCCESS, HCMNOTIFICATION,
            },
            HumanInterfaceDevice::{
                HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
                HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString,
                HidP_GetCaps, PHIDP_PREPARSED_DATA,
            },
            Properties::{
                DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_ContainerId,
                DEVPKEY_Device_FriendlyName, DEVPKEY_Device_InstanceId, DEVPROPTYPE,
            },
        },
        Foundation::{CloseHandle, DEVPROPKEY, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        },
    },
    core::{GUID, PCWSTR},
};

/// Página "Generic Desktop" do HID e os usos de joystick e gamepad.
const GENERIC_DESKTOP: u16 = 0x01;
const JOYSTICK: u16 = 0x04;
const GAMEPAD: u16 = 0x05;
/// O container dos dispositivos que fazem parte do próprio computador.
const COMPUTER: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);

pub struct WindowsControllers;

impl Controllers for WindowsControllers {
    fn list(&self) -> io::Result<Vec<Controller>> {
        let mut controllers: Vec<Controller> = Vec::new();
        for path in hid_interfaces()? {
            // Um aparelho pode ter várias interfaces; basta uma entrada.
            if let Some(controller) = read(&path)
                && !controllers.iter().any(|known| known.id == controller.id)
            {
                controllers.push(controller);
            }
        }
        controllers.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        Ok(controllers)
    }
}

/// Os caminhos das interfaces HID presentes, terminados em zero.
fn hid_interfaces() -> io::Result<Vec<Vec<u16>>> {
    // SAFETY: a função só preenche o GUID devolvido.
    let class = unsafe { HidD_GetHidGuid() };
    // A lista pode crescer entre a medida e a leitura.
    for _ in 0..3 {
        let mut length = 0;
        // SAFETY: os ponteiros valem durante a chamada.
        let result = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &mut length,
                &class,
                PCWSTR::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if result != CR_SUCCESS {
            break;
        }
        let mut buffer = vec![0; length as usize];
        // SAFETY: o tamanho do buffer vai junto com a fatia.
        let result = unsafe {
            CM_Get_Device_Interface_ListW(
                &class,
                PCWSTR::null(),
                &mut buffer,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if result == CR_SUCCESS {
            return Ok(buffer
                .split(|&unit| unit == 0)
                .filter(|path| !path.is_empty())
                .map(|path| path.iter().copied().chain([0]).collect())
                .collect());
        }
    }
    Err(io::Error::other("o Windows não listou os dispositivos HID"))
}

/// O que a interface HID informa sobre si.
struct Hid {
    vendor: u16,
    product: u16,
    name: Option<String>,
}

/// Fecha o identificador ao sair de escopo.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: o identificador veio do `CreateFileW` e só é fechado aqui.
        // Uma falha ao fechar não tem o que ser feito.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None` se a interface não é de um controle ou não pôde ser aberta.
fn open_gamepad(path: &[u16]) -> Option<Hid> {
    // Sem acesso de leitura nem de escrita: só para perguntar o que é.
    // SAFETY: `path` termina em zero.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()
    .map(Handle)?;

    let mut data = PHIDP_PREPARSED_DATA::default();
    // SAFETY: o identificador está aberto e `data` é liberado logo abaixo.
    if !unsafe { HidD_GetPreparsedData(handle.0, &mut data) } {
        return None;
    }
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `data` acabou de ser obtido e é liberado uma única vez.
    let status = unsafe {
        let status = HidP_GetCaps(data, &mut caps);
        HidD_FreePreparsedData(data);
        status
    };
    if status != HIDP_STATUS_SUCCESS
        || caps.UsagePage != GENERIC_DESKTOP
        || !matches!(caps.Usage, JOYSTICK | GAMEPAD)
    {
        return None;
    }

    let mut attributes = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    // SAFETY: `Size` descreve a estrutura entregue.
    if !unsafe { HidD_GetAttributes(handle.0, &mut attributes) } {
        return None;
    }
    let mut name = [0u16; 127];
    // SAFETY: o tamanho informado, em bytes, é o do buffer.
    let named = unsafe {
        HidD_GetProductString(
            handle.0,
            name.as_mut_ptr().cast(),
            size_of_val(&name) as u32,
        )
    };
    Some(Hid {
        vendor: attributes.VendorID,
        product: attributes.ProductID,
        name: named.then(|| text(&name)).filter(|name| !name.is_empty()),
    })
}

/// Um nó da árvore de dispositivos.
struct Node {
    handle: u32,
    id: String,
}

fn read(path: &[u16]) -> Option<Controller> {
    let hid = open_gamepad(path)?;
    let instance = interface_property(path, &DEVPKEY_Device_InstanceId)?;
    let instance: Vec<u16> = instance.encode_utf16().chain([0]).collect();
    let mut handle = 0;
    // SAFETY: `instance` termina em zero.
    let result = unsafe {
        CM_Locate_DevNodeW(
            &mut handle,
            PCWSTR(instance.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    };
    if result != CR_SUCCESS {
        return None;
    }

    // Do controle até a raiz: o barramento pode estar acima do aparelho.
    let mut chain = vec![node(handle)?];
    while let Some(parent) = parent(chain.last()?.handle) {
        chain.push(parent);
    }
    let own = container(handle).filter(|id| *id != COMPUTER);
    let device = chain
        .iter()
        .take_while(|node| own.is_some() && container(node.handle) == own)
        .last()
        // Embutido no computador: vale o nó logo acima da interface.
        .or_else(|| chain.get(1))
        .unwrap_or(&chain[0]);

    let ids: Vec<String> = chain.iter().map(|node| node.id.clone()).collect();
    let friendly = node_property(device.handle, &DEVPKEY_Device_FriendlyName);
    let reported = node_property(device.handle, &DEVPKEY_Device_BusReportedDeviceDesc);
    // No Bluetooth, o nome conhecido do usuário é o amigável; no USB o amigável é
    // genérico ("Controlador XBOX 360"), e o aparelho informa o seu.
    let bluetooth = connection(&ids, 0, 0, "") == wc_core::Connection::Bluetooth;
    let name = if bluetooth {
        friendly.or(hid.name).or(reported)
    } else {
        reported.or(hid.name).or(friendly)
    }
    .unwrap_or_else(|| format!("{:04X}:{:04X}", hid.vendor, hid.product));

    Some(Controller {
        connection: connection(&ids, hid.vendor, hid.product, &name),
        id: device.id.clone(),
        name,
    })
}

fn node(handle: u32) -> Option<Node> {
    let mut id = [0u16; 201];
    // SAFETY: o tamanho do buffer vai junto com a fatia.
    let result = unsafe { CM_Get_Device_IDW(handle, &mut id, 0) };
    (result == CR_SUCCESS).then(|| Node {
        handle,
        id: text(&id),
    })
}

fn parent(handle: u32) -> Option<Node> {
    let mut parent = 0;
    // SAFETY: o ponteiro vale durante a chamada.
    let result = unsafe { CM_Get_Parent(&mut parent, handle, 0) };
    if result != CR_SUCCESS {
        return None;
    }
    node(parent)
}

/// Os bytes de uma propriedade de texto ou GUID; 1 KiB cobre as usadas aqui.
fn property_buffer(read: impl FnOnce(*mut u8, &mut u32) -> bool) -> Option<Vec<u8>> {
    let mut buffer = vec![0; 1024];
    let mut size = buffer.len() as u32;
    read(buffer.as_mut_ptr(), &mut size).then(|| {
        buffer.truncate(size as usize);
        buffer
    })
}

fn node_bytes(handle: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    property_buffer(|buffer, size| {
        let mut kind = DEVPROPTYPE::default();
        // SAFETY: `size` é o tamanho de `buffer`.
        let result =
            unsafe { CM_Get_DevNode_PropertyW(handle, key, &mut kind, Some(buffer), size, 0) };
        result == CR_SUCCESS
    })
}

fn node_property(handle: u32, key: &DEVPROPKEY) -> Option<String> {
    node_bytes(handle, key)
        .map(|bytes| wide_text(&bytes))
        .filter(|text| !text.is_empty())
}

fn container(handle: u32) -> Option<GUID> {
    let bytes = node_bytes(handle, &DEVPKEY_Device_ContainerId)?;
    let bytes: [u8; 16] = bytes.try_into().ok()?;
    let [a, b, c, d, e, f, g, h, rest @ ..] = bytes;
    Some(GUID::from_values(
        u32::from_le_bytes([a, b, c, d]),
        u16::from_le_bytes([e, f]),
        u16::from_le_bytes([g, h]),
        rest,
    ))
}

fn interface_property(path: &[u16], key: &DEVPROPKEY) -> Option<String> {
    property_buffer(|buffer, size| {
        let mut kind = DEVPROPTYPE::default();
        // SAFETY: `path` termina em zero e `size` é o tamanho de `buffer`.
        let result = unsafe {
            CM_Get_Device_Interface_PropertyW(
                PCWSTR(path.as_ptr()),
                key,
                &mut kind,
                Some(buffer),
                size,
                0,
            )
        };
        result == CR_SUCCESS
    })
    .map(|bytes| wide_text(&bytes))
}

/// UTF-16 até o primeiro zero.
fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
        .trim()
        .to_string()
}

fn wide_text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    text(&units)
}

/// Mantém o pedido de avisos do Windows enquanto existir.
pub struct DeviceWatch {
    notification: HCMNOTIFICATION,
    /// Entregue ao Windows como contexto; liberado depois de cancelar o pedido.
    sender: *mut Sender<()>,
}

impl DeviceWatch {
    /// Avisa em `changes` a cada interface HID que chega ou sai. Os avisos vêm em
    /// rajadas: um canal com um só lugar os junta.
    pub fn start(changes: Sender<()>) -> io::Result<Self> {
        let mut filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            ..Default::default()
        };
        // SAFETY: o tipo do filtro escolhe este campo da união.
        filter.u.DeviceInterface.ClassGuid = unsafe { HidD_GetHidGuid() };
        let sender = Box::into_raw(Box::new(changes));
        let mut notification = HCMNOTIFICATION::default();
        // SAFETY: o contexto vive até o `Drop`, que antes cancela o pedido.
        let result = unsafe {
            CM_Register_Notification(
                &filter,
                Some(sender.cast_const().cast()),
                Some(changed),
                &mut notification,
            )
        };
        if result != CR_SUCCESS {
            // SAFETY: o Windows recusou o pedido e não guardou o ponteiro.
            drop(unsafe { Box::from_raw(sender) });
            return Err(io::Error::other(format!(
                "o Windows recusou o pedido de avisos ({})",
                result.0
            )));
        }
        Ok(Self {
            notification,
            sender,
        })
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        // SAFETY: o cancelamento espera os avisos em andamento terminarem.
        let result = unsafe { CM_Unregister_Notification(self.notification) };
        if result == CR_SUCCESS {
            // SAFETY: ninguém mais usa o contexto.
            drop(unsafe { Box::from_raw(self.sender) });
        } else {
            wc_core::log!("não foi possível cancelar os avisos de dispositivos");
        }
    }
}

/// Chamada pelo Windows em uma thread dele.
unsafe extern "system" fn changed(
    _: HCMNOTIFICATION,
    context: *const c_void,
    _: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    // SAFETY: o contexto é o `Sender` registrado, vivo enquanto houver avisos.
    let sender = unsafe { &*context.cast::<Sender<()>>() };
    // Canal cheio: já há uma releitura pendente.
    let _ = sender.try_send(());
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_lists_the_controllers_without_failing() {
        let controllers = WindowsControllers.list().unwrap();
        // Visível com `-- --nocapture`.
        for controller in &controllers {
            println!("{controller:?}");
        }
        assert!(
            controllers
                .iter()
                .all(|controller| !controller.name.is_empty())
        );
    }

    #[test]
    fn the_watch_registers_and_unregisters() {
        let (sender, _receiver) = async_channel::bounded(1);
        assert!(DeviceWatch::start(sender).is_ok());
    }
}
