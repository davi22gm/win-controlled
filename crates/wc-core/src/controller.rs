//! Os controles ligados ao computador e como cada um está conectado.

use std::io;

/// Por onde o controle fala com o computador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Bluetooth,
    /// Receptor sem fio USB.
    Dongle,
    Cable,
    /// Dispositivo virtual ou fora dos barramentos conhecidos.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controller {
    /// Identifica o aparelho entre uma leitura e outra.
    pub id: String,
    pub name: String,
    pub connection: Connection,
}

/// Quem sabe ler os controles do sistema, fornecido por quem monta o app. A
/// leitura pode demorar e não deve ser feita na thread da interface.
pub trait Controllers: Send + Sync {
    fn list(&self) -> io::Result<Vec<Controller>>;
}

/// Receptores que o nome sozinho não denuncia, por fabricante e produto.
const DONGLES: &[(u16, u16)] = &[
    // 8BitDo Ultimate 2.4G.
    (0x2dc8, 0x3106),
    // Receptor sem fio do Xbox 360.
    (0x045e, 0x0719),
    // Adaptador sem fio do DualShock 4.
    (0x054c, 0x0ba0),
];

/// Palavras no nome que um receptor sem fio costuma anunciar.
const DONGLE_WORDS: &[&str] = &["wireless", "receiver", "dongle", "adapter", "2.4g"];

/// Deduz a conexão. `devices` são os identificadores do Windows, do controle até
/// o aparelho. O Windows informa o Bluetooth, mas não distingue um receptor de um
/// cabo: os dois são USB, e a diferença vem do modelo e do nome.
pub fn connection(devices: &[String], vendor: u16, product: u16, name: &str) -> Connection {
    let on_bus = |bus: &str| {
        devices.iter().any(|id| {
            id.get(..bus.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(bus))
        })
    };
    if on_bus("BTH") {
        return Connection::Bluetooth;
    }
    if !on_bus("USB\\") {
        return Connection::Unknown;
    }
    let name = name.to_lowercase();
    if DONGLES.contains(&(vendor, product)) || DONGLE_WORDS.iter().any(|word| name.contains(word)) {
        Connection::Dongle
    } else {
        Connection::Cable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_bluetooth_ancestor_wins_over_the_name() {
        let devices = ids(&[r"HID\{00001124}_VID&0002054c", r"BTHENUM\Dev_001122"]);
        assert_eq!(
            connection(&devices, 0x054c, 0x09cc, "Wireless Controller"),
            Connection::Bluetooth
        );
    }

    #[test]
    fn usb_is_a_dongle_by_model_or_name_and_a_cable_otherwise() {
        let devices = ids(&[
            r"HID\VID_2DC8&PID_3106&IG_00\9",
            r"usb\VID_2DC8&PID_3106\E4",
        ]);
        assert_eq!(
            connection(&devices, 0x2dc8, 0x3106, "Pad"),
            Connection::Dongle
        );
        assert_eq!(
            connection(&devices, 1, 2, "USB Wireless Receiver"),
            Connection::Dongle
        );
        assert_eq!(connection(&devices, 1, 2, "Gamepad"), Connection::Cable);
    }

    #[test]
    fn a_virtual_device_has_no_known_connection() {
        let devices = ids(&[r"HID\VID_045E&PID_028E", r"ROOT\SYSTEM\0001"]);
        assert_eq!(connection(&devices, 1, 2, "Wireless"), Connection::Unknown);
    }
}
