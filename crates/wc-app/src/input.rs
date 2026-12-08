//! Leitura ao vivo de um controle e a vibração curta de resposta.
//!
//! Os compatíveis com Xbox são lidos pela interface XUSB do próprio aparelho,
//! que separa os gatilhos e distingue dois controles iguais. Ela não é
//! documentada pela Microsoft; o formato segue o do projeto OpenXInput. Os
//! demais são lidos pelos relatórios HID.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{io, thread, time::Duration};

use wc_core::input::{Input, LiveInput, Stick, fraction, hat};
use windows::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
                CM_Get_Device_Interface_ListW, CR_SUCCESS,
            },
            HumanInterfaceDevice::{
                HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
                HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetButtonCaps, HidP_GetCaps,
                HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input,
                PHIDP_PREPARSED_DATA,
            },
        },
        Foundation::{
            ERROR_BUSY, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
            FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
        },
        System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED},
    },
    core::{GUID, PCWSTR},
};

use crate::controllers::Handle;

/// A interface dos controles de Xbox.
const XUSB: GUID = GUID::from_u128(0xec87f1e3_c13b_4100_b5f7_8b84d54260cb);
const XUSB_GET_INFORMATION: u32 = 0x8000_6000;
const XUSB_GET_STATE: u32 = 0x8000_e00c;
const XUSB_SET_STATE: u32 = 0x8000_a010;
/// Marca, no comando, que os valores são dos motores.
const XUSB_VIBRATION: u8 = 0x02;
/// Um toque leve: só o motor menor, por um instante.
const BUZZ_STRENGTH: u8 = 90;
const BUZZ: Duration = Duration::from_millis(45);
/// Maior que os dois formatos de estado.
const XUSB_STATE_SIZE: usize = 29;

/// Páginas e usos HID.
const GENERIC_DESKTOP: u16 = 0x01;
const SIMULATION: u16 = 0x02;
const BUTTON: u16 = 0x09;
const X: u16 = 0x30;
const Y: u16 = 0x31;
const Z: u16 = 0x32;
const RZ: u16 = 0x35;
const WHEEL: u16 = 0x38;
const HAT: u16 = 0x39;
const ACCELERATOR: u16 = 0xc4;
const BRAKE: u16 = 0xc5;

fn open(path: &[u16], access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<Handle> {
    // SAFETY: `path` termina em zero.
    unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    }
    .map(Handle)
    .map_err(io::Error::other)
}

/// A interface XUSB do aparelho `id`, se ele for um controle de Xbox.
fn xusb_path(id: &str) -> Option<Vec<u16>> {
    let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let id = PCWSTR(id.as_ptr());
    let mut length = 0;
    // SAFETY: `id` termina em zero e os ponteiros valem durante a chamada.
    let result = unsafe {
        CM_Get_Device_Interface_List_SizeW(
            &mut length,
            &XUSB,
            id,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        )
    };
    if result != CR_SUCCESS {
        return None;
    }
    let mut list = vec![0; length as usize];
    // SAFETY: o tamanho do buffer vai junto com a fatia.
    let result = unsafe {
        CM_Get_Device_Interface_ListW(&XUSB, id, &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
    };
    let end = list.iter().position(|&unit| unit == 0)?;
    (result == CR_SUCCESS && end > 0).then(|| list[..=end].to_vec())
}

struct Xbox {
    device: Handle,
    version: u16,
    last: Input,
}

// SAFETY: o identificador pode ser usado de qualquer thread, e só uma por vez o
// usa, por `&mut`.
unsafe impl Send for Xbox {}

fn control(device: HANDLE, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<()> {
    let mut returned = 0;
    // SAFETY: os tamanhos informados são os das fatias.
    unsafe {
        DeviceIoControl(
            device,
            code,
            (!input.is_empty()).then(|| input.as_ptr().cast()),
            input.len() as u32,
            Some(output.as_mut_ptr().cast()),
            output.len() as u32,
            Some(&mut returned),
            None,
        )
    }
    .map_err(io::Error::other)
}

fn is_busy_error(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|error| error.downcast_ref::<windows::core::Error>())
        .is_some_and(|error| error.code() == ERROR_BUSY.to_hresult())
}

pub fn is_xbox(id: &str) -> bool {
    xusb_path(id).is_some()
}

/// `None` se o dispositivo não é um controle de Xbox.
pub fn open_xbox(id: &str) -> Option<io::Result<Box<dyn LiveInput>>> {
    let path = xusb_path(id)?;
    Some(
        open(
            &path,
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_FLAGS_AND_ATTRIBUTES(0),
        )
        .and_then(|device| {
            let mut information = [0; 12];
            control(device.0, XUSB_GET_INFORMATION, &[], &mut information)?;
            let version = u16::from_le_bytes([information[0], information[1]]);
            let last = xbox_input(&[0; XUSB_STATE_SIZE], false);
            Ok(Box::new(Xbox {
                device,
                version,
                last,
            }) as Box<dyn LiveInput>)
        }),
    )
}

impl LiveInput for Xbox {
    fn read(&mut self) -> io::Result<Input> {
        // O pedido é só o número do controle neste aparelho, sempre o primeiro;
        // a partir da versão 1.1, precedido da versão.
        let old = self.version == 0x0100;
        let request: &[u8] = if old { &[0] } else { &[0x01, 0x01, 0] };
        let mut state = [0; XUSB_STATE_SIZE];
        match control(self.device.0, XUSB_GET_STATE, request, &mut state) {
            Ok(()) => self.last = xbox_input(&state, old),
            // Outro programa lendo o mesmo controle neste instante.
            Err(error) if is_busy_error(&error) => {}
            Err(error) => return Err(error),
        }
        Ok(self.last.clone())
    }
}

/// Uma vibração curta num controle de Xbox. Bloqueia enquanto vibra. Os demais
/// controles não são suportados.
pub fn buzz(id: &str) -> io::Result<()> {
    let Some(path) = xusb_path(id) else {
        return Ok(());
    };
    let device = open(
        &path,
        (GENERIC_READ | GENERIC_WRITE).0,
        FILE_FLAGS_AND_ATTRIBUTES(0),
    )?;
    // Controle do aparelho, luzes, motor grande, motor pequeno e o que mudar.
    let motors = |small| [0, 0, 0, small, XUSB_VIBRATION];
    control(device.0, XUSB_SET_STATE, &motors(BUZZ_STRENGTH), &mut [])?;
    thread::sleep(BUZZ);
    control(device.0, XUSB_SET_STATE, &motors(0), &mut [])
}

fn xbox_input(state: &[u8; XUSB_STATE_SIZE], old: bool) -> Input {
    // Onde começam os botões em cada formato.
    let at = if old { 8 } else { 11 };
    let word = |offset: usize| [state[at + offset], state[at + offset + 1]];
    let axis = |offset| i16::from_le_bytes(word(offset));
    gamepad_input(
        u16::from_le_bytes(word(0)),
        [state[at + 2], state[at + 3]],
        [axis(4), axis(6), axis(8), axis(10)],
    )
}

/// Os dados de um controle de Xbox como o Windows os numera: botões em bits,
/// gatilhos e os quatro eixos.
pub fn gamepad_input(buttons: u16, triggers: [u8; 2], axes: [i16; 4]) -> Input {
    let pressed = |mask: u16| buttons & mask != 0;
    let axis = |value: i16| (f32::from(value) / 32767.).max(-1.);
    let [left_x, left_y, right_x, right_y] = axes;
    Input {
        xbox: true,
        // A, B, X, Y, LB, RB, Back, Start, LS, RS e Guide.
        buttons: [
            0x1000, 0x2000, 0x4000, 0x8000, 0x0100, 0x0200, 0x0020, 0x0010, 0x0040, 0x0080, 0x0400,
        ]
        .map(pressed)
        .to_vec(),
        dpad: Some([0x0001, 0x0008, 0x0002, 0x0004].map(pressed)),
        sticks: vec![
            Stick {
                x: axis(left_x),
                y: axis(left_y),
            },
            Stick {
                x: axis(right_x),
                y: axis(right_y),
            },
        ],
        triggers: triggers.map(|value| f32::from(value) / 255.).to_vec(),
        axes: Vec::new(),
    }
}

/// Um valor declarado pelo controle.
#[derive(Clone, Copy)]
struct Value {
    page: u16,
    usage: u16,
    min: i64,
    max: i64,
    bits: u16,
    /// O último lido.
    current: i64,
}

impl Value {
    /// De -1 a 1.
    fn centered(&self) -> f32 {
        fraction(self.current, self.min, self.max) * 2. - 1.
    }
}

/// Os dados do HID que descrevem os relatórios.
struct Preparsed(PHIDP_PREPARSED_DATA);

impl Drop for Preparsed {
    fn drop(&mut self) {
        // SAFETY: obtido de `HidD_GetPreparsedData` e liberado só aqui.
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

struct Hid {
    device: Handle,
    data: Preparsed,
    values: Vec<Value>,
    buttons: Vec<bool>,
    /// Onde o Windows escreve enquanto a leitura está pendente; por isso os dois
    /// ficam em endereços fixos.
    report: Vec<u8>,
    overlapped: Box<OVERLAPPED>,
    pending: bool,
}

// SAFETY: os ponteiros são deste valor, e só uma thread por vez o usa, por `&mut`.
unsafe impl Send for Hid {}

/// Abre pela interface HID `path`.
pub fn open_hid(path: &[u16]) -> io::Result<Box<dyn LiveInput>> {
    let device = open(path, GENERIC_READ.0, FILE_FLAG_OVERLAPPED)?;
    let mut data = PHIDP_PREPARSED_DATA::default();
    // SAFETY: o identificador está aberto.
    if !unsafe { HidD_GetPreparsedData(device.0, &mut data) } {
        return Err(io::Error::last_os_error());
    }
    let data = Preparsed(data);
    let mut caps = HIDP_CAPS::default();
    // SAFETY: `data` é válido.
    if unsafe { HidP_GetCaps(data.0, &mut caps) } != HIDP_STATUS_SUCCESS {
        return Err(io::Error::other("o controle não descreve os relatórios"));
    }

    let mut count = caps.NumberInputButtonCaps;
    let mut button_caps = vec![HIDP_BUTTON_CAPS::default(); count as usize];
    let mut buttons = 0;
    if count > 0 {
        // SAFETY: o vetor tem `count` itens.
        let status =
            unsafe { HidP_GetButtonCaps(HidP_Input, button_caps.as_mut_ptr(), &mut count, data.0) };
        if status == HIDP_STATUS_SUCCESS {
            for cap in &button_caps[..count as usize] {
                if cap.UsagePage == BUTTON {
                    // SAFETY: `IsRange` diz qual lado da união vale.
                    let last = unsafe {
                        if cap.IsRange {
                            cap.Anonymous.Range.UsageMax
                        } else {
                            cap.Anonymous.NotRange.Usage
                        }
                    };
                    buttons = buttons.max(last.min(128));
                }
            }
        }
    }

    let mut count = caps.NumberInputValueCaps;
    let mut value_caps = vec![HIDP_VALUE_CAPS::default(); count as usize];
    let mut values = Vec::new();
    if count > 0 {
        // SAFETY: o vetor tem `count` itens.
        let status =
            unsafe { HidP_GetValueCaps(HidP_Input, value_caps.as_mut_ptr(), &mut count, data.0) };
        if status == HIDP_STATUS_SUCCESS {
            for cap in &value_caps[..count as usize] {
                // SAFETY: `IsRange` diz qual lado da união vale.
                let (first, last) = unsafe {
                    if cap.IsRange {
                        (cap.Anonymous.Range.UsageMin, cap.Anonymous.Range.UsageMax)
                    } else {
                        let usage = cap.Anonymous.NotRange.Usage;
                        (usage, usage)
                    }
                };
                for usage in first..=last.min(first.saturating_add(31)) {
                    let known = match cap.UsagePage {
                        GENERIC_DESKTOP => (X..=HAT).contains(&usage),
                        SIMULATION => matches!(usage, ACCELERATOR | BRAKE),
                        _ => false,
                    };
                    if !known {
                        continue;
                    }
                    let min = i64::from(cap.LogicalMin);
                    let mut max = i64::from(cap.LogicalMax);
                    // Um máximo "negativo" é o maior valor sem sinal.
                    if max <= min {
                        max = (1 << cap.BitSize.min(32)) - 1;
                    }
                    // Em repouso até o primeiro relatório: no meio os analógicos,
                    // soltos os gatilhos e o direcional.
                    let current = if cap.UsagePage == SIMULATION {
                        min
                    } else if usage == HAT {
                        max + 1
                    } else {
                        (min + max + 1) / 2
                    };
                    values.push(Value {
                        page: cap.UsagePage,
                        usage,
                        min,
                        max,
                        bits: cap.BitSize,
                        current,
                    });
                }
            }
        }
    }

    Ok(Box::new(Hid {
        device,
        data,
        values,
        buttons: vec![false; usize::from(buttons)],
        report: vec![0; usize::from(caps.InputReportByteLength)],
        overlapped: Box::default(),
        pending: false,
    }))
}

impl Hid {
    /// Interpreta o relatório que acabou de chegar. Um controle pode ter vários
    /// tipos; o que um não traz fica como estava.
    fn parse(&mut self) {
        let mut usages = vec![0; self.buttons.len()];
        let mut count = usages.len() as u32;
        if count > 0 {
            // SAFETY: `count` é o tamanho de `usages`.
            let status = unsafe {
                HidP_GetUsages(
                    HidP_Input,
                    BUTTON,
                    None,
                    usages.as_mut_ptr(),
                    &mut count,
                    self.data.0,
                    &mut self.report,
                )
            };
            if status == HIDP_STATUS_SUCCESS {
                self.buttons.fill(false);
                for &usage in &usages[..count as usize] {
                    if let Some(button) = self.buttons.get_mut(usize::from(usage).wrapping_sub(1)) {
                        *button = true;
                    }
                }
            }
        }
        for value in &mut self.values {
            let mut raw = 0;
            // SAFETY: os ponteiros valem durante a chamada.
            let status = unsafe {
                HidP_GetUsageValue(
                    HidP_Input,
                    value.page,
                    None,
                    value.usage,
                    &mut raw,
                    self.data.0,
                    &self.report,
                )
            };
            if status == HIDP_STATUS_SUCCESS {
                value.current = signed(raw, value.bits, value.min);
            }
        }
    }

    fn input(&self) -> Input {
        let find = |page, usage| {
            self.values
                .iter()
                .find(|value| value.page == page && value.usage == usage)
        };
        let mut input = Input {
            buttons: self.buttons.clone(),
            dpad: find(GENERIC_DESKTOP, HAT).map(|value| hat(value.current, value.min)),
            ..Input::default()
        };
        let mut used = vec![HAT];
        for (horizontal, vertical) in [(X, Y), (Z, RZ)] {
            if let (Some(x), Some(y)) = (
                find(GENERIC_DESKTOP, horizontal),
                find(GENERIC_DESKTOP, vertical),
            ) {
                // No HID, o eixo vertical cresce para baixo.
                input.sticks.push(Stick {
                    x: x.centered(),
                    y: -y.centered(),
                });
                used.extend([horizontal, vertical]);
            }
        }
        input.triggers = [BRAKE, ACCELERATOR]
            .into_iter()
            .filter_map(|usage| find(SIMULATION, usage))
            .map(|value| fraction(value.current, value.min, value.max))
            .collect();
        input.axes = self
            .values
            .iter()
            .filter(|value| {
                value.page == GENERIC_DESKTOP
                    && value.usage <= WHEEL
                    && !used.contains(&value.usage)
            })
            .map(Value::centered)
            .collect();
        input
    }
}

/// O valor com o sinal, quando a faixa declarada tem negativos.
fn signed(raw: u32, bits: u16, min: i64) -> i64 {
    let raw = i64::from(raw);
    if min < 0 && (1..=32).contains(&bits) && raw >= 1 << (bits - 1) {
        raw - (1 << bits)
    } else {
        raw
    }
}

impl LiveInput for Hid {
    fn read(&mut self) -> io::Result<Input> {
        // Consome o que se acumulou, sem esperar pelo próximo relatório.
        for _ in 0..64 {
            if !self.pending {
                *self.overlapped = OVERLAPPED::default();
                // SAFETY: o relatório e `overlapped` vivem até a leitura acabar,
                // o que o `Drop` garante.
                let started = unsafe {
                    ReadFile(
                        self.device.0,
                        Some(&mut self.report),
                        None,
                        Some(&mut *self.overlapped),
                    )
                };
                if let Err(error) = started
                    && error.code() != ERROR_IO_PENDING.to_hresult()
                {
                    return Err(io::Error::other(error));
                }
                self.pending = true;
            }
            let mut length = 0;
            // SAFETY: é a leitura iniciada acima.
            let done = unsafe {
                GetOverlappedResult(self.device.0, &*self.overlapped, &mut length, false)
            };
            match done {
                Ok(()) => {
                    self.pending = false;
                    self.parse();
                }
                Err(error) if error.code() == ERROR_IO_INCOMPLETE.to_hresult() => break,
                Err(error) => {
                    self.pending = false;
                    return Err(io::Error::other(error));
                }
            }
        }
        Ok(self.input())
    }
}

impl Drop for Hid {
    fn drop(&mut self) {
        if !self.pending {
            return;
        }
        let mut length = 0;
        // SAFETY: cancela a leitura pendente e espera ela acabar antes de o
        // relatório ser liberado. Os erros só dizem que foi cancelada.
        unsafe {
            let _ = CancelIoEx(self.device.0, Some(&*self.overlapped));
            let _ = GetOverlappedResult(self.device.0, &*self.overlapped, &mut length, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_xbox_state_is_read_at_the_right_offsets() {
        let mut state = [0; XUSB_STATE_SIZE];
        // A e cima; gatilho direito no fundo; analógico esquerdo à direita.
        state[11..13].copy_from_slice(&0x1001u16.to_le_bytes());
        state[14] = 255;
        state[15..17].copy_from_slice(&32767i16.to_le_bytes());

        let input = xbox_input(&state, false);
        assert!(input.buttons[0] && !input.buttons[1]);
        assert_eq!(input.dpad, Some([true, false, false, false]));
        assert_eq!(input.triggers, [0., 1.]);
        assert_eq!(input.sticks[0], Stick { x: 1., y: 0. });
        assert_eq!(input.axis_count(), 6);
    }

    #[test]
    fn negative_ranges_extend_the_sign() {
        assert_eq!(signed(0xff, 8, -127), -1);
        assert_eq!(signed(0xff, 8, 0), 255);
    }
}
