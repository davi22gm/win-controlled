//! Os controles ligados ao computador e como cada um está conectado.

use std::io;

use serde::{Deserialize, Serialize};

use crate::input::LiveInput;

/// Por onde o controle fala com o computador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Connection {
    Bluetooth,
    /// Receptor sem fio USB.
    Dongle,
    Cable,
    /// Dispositivo virtual ou fora dos barramentos conhecidos.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controller {
    /// Identifica o aparelho entre uma leitura e outra.
    pub id: String,
    pub name: String,
    pub connection: Connection,
    /// Códigos USB do fabricante e do modelo, e a revisão informada pelo
    /// aparelho. Zero quando desconhecidos.
    #[serde(default)]
    pub vendor: u16,
    #[serde(default)]
    pub product: u16,
    #[serde(default)]
    pub revision: u16,
    /// Desativado no Windows: nenhum programa recebe os comandos dele. Quem
    /// sabe é o sistema, então não é gravado.
    #[serde(skip)]
    pub silenced: bool,
}

/// Quem sabe ler os controles do sistema, fornecido por quem monta o app. A
/// leitura pode demorar e não deve ser feita na thread da interface.
pub trait Controllers: Send + Sync {
    /// Os controles ativos. Os silenciados somem desta lista.
    fn list(&self) -> io::Result<Vec<Controller>>;

    /// Abre o controle para o teste ao vivo.
    fn open(&self, id: &str) -> io::Result<Box<dyn LiveInput>>;

    /// Se o aparelho está desativado; `None` se não está ligado ao computador.
    fn is_silenced(&self, id: &str) -> Option<bool>;

    /// Desativa ou reativa o aparelho. Bloqueia enquanto o Windows pede a
    /// permissão de administrador, e só dá certo se a mudança já valer.
    fn set_silenced(&self, id: &str, silenced: bool) -> io::Result<()>;
}

/// Os ativos e, dos que o app já silenciou, os que continuam desativados: o
/// Windows deixa de listá-los, então vêm do que foi lembrado.
pub fn with_silenced(
    controllers: &dyn Controllers,
    remembered: &[Controller],
) -> io::Result<Vec<Controller>> {
    let mut all = controllers.list()?;
    for known in remembered {
        if !all.iter().any(|controller| controller.id == known.id)
            && controllers.is_silenced(&known.id) == Some(true)
        {
            all.push(Controller {
                silenced: true,
                ..known.clone()
            });
        }
    }
    all.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(all)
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

    struct Fake;

    impl Controllers for Fake {
        fn list(&self) -> io::Result<Vec<Controller>> {
            Ok(vec![controller("active")])
        }

        fn is_silenced(&self, id: &str) -> Option<bool> {
            match id {
                "off" => Some(true),
                "on" => Some(false),
                _ => None,
            }
        }

        fn open(&self, _: &str) -> io::Result<Box<dyn LiveInput>> {
            Err(io::Error::other("sem aparelho"))
        }

        fn set_silenced(&self, _: &str, _: bool) -> io::Result<()> {
            Ok(())
        }
    }

    fn controller(id: &str) -> Controller {
        Controller {
            id: id.into(),
            name: id.into(),
            connection: Connection::Cable,
            vendor: 0,
            product: 0,
            revision: 0,
            silenced: false,
        }
    }

    #[test]
    fn only_remembered_controllers_still_disabled_join_the_list() {
        let remembered = ["off", "on", "gone", "active"].map(controller);
        let all = with_silenced(&Fake, &remembered).unwrap();
        let seen: Vec<_> = all
            .iter()
            .map(|controller| (controller.id.as_str(), controller.silenced))
            .collect();
        assert_eq!(seen, [("active", false), ("off", true)]);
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
