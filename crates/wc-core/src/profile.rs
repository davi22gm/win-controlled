//! Os perfis de configuração de cada controle: zonas mortas dos analógicos e
//! curso dos gatilhos.

use serde::{Deserialize, Serialize};

use crate::input::{Input, Stick};

/// Quantos perfis um controle pode ter, contando o padrão.
pub const MAX_PROFILES: usize = 10;
/// Tamanho máximo do nome de um perfil, em caracteres.
pub const MAX_NAME: usize = 40;

/// O trecho útil de um analógico ou gatilho, em porcentagem do curso: abaixo de
/// `min` nada acontece, e `max` já vale o curso inteiro. `min` é sempre menor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Range {
    pub min: u8,
    pub max: u8,
}

impl Default for Range {
    fn default() -> Self {
        Self { min: 0, max: 100 }
    }
}

impl Range {
    #[must_use]
    pub fn with_min(self, min: u8) -> Self {
        Self {
            min: min.min(self.max.saturating_sub(1)),
            ..self
        }
    }

    #[must_use]
    pub fn with_max(self, max: u8) -> Self {
        Self {
            max: max.clamp(self.min.saturating_add(1), 100),
            ..self
        }
    }

    /// Um valor de 0 a 1 do aparelho, já com o curso ajustado.
    pub fn apply(self, value: f32) -> f32 {
        let (min, max) = (f32::from(self.min) / 100., f32::from(self.max) / 100.);
        ((value - min) / (max - min)).clamp(0., 1.)
    }

    /// Corrige um valor editado à mão no arquivo.
    fn fixed(self) -> Self {
        let max = self.max.clamp(1, 100);
        Self {
            min: self.min.min(max - 1),
            max,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    LeftStick,
    RightStick,
    LeftTrigger,
    RightTrigger,
}

impl Part {
    pub const ALL: [Self; 4] = [
        Self::LeftStick,
        Self::RightStick,
        Self::LeftTrigger,
        Self::RightTrigger,
    ];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub left_stick: Range,
    pub right_stick: Range,
    pub left_trigger: Range,
    pub right_trigger: Range,
}

impl Config {
    pub fn range(&self, part: Part) -> Range {
        match part {
            Part::LeftStick => self.left_stick,
            Part::RightStick => self.right_stick,
            Part::LeftTrigger => self.left_trigger,
            Part::RightTrigger => self.right_trigger,
        }
    }

    pub fn set(&mut self, part: Part, range: Range) {
        *match part {
            Part::LeftStick => &mut self.left_stick,
            Part::RightStick => &mut self.right_stick,
            Part::LeftTrigger => &mut self.left_trigger,
            Part::RightTrigger => &mut self.right_trigger,
        } = range;
    }

    /// Corrige valores que vieram de um arquivo.
    #[must_use]
    fn fixed(mut self) -> Self {
        for part in Part::ALL {
            self.set(part, self.range(part).fixed());
        }
        self
    }

    /// Um analógico com a zona morta e o alcance de `range`. A zona morta é um
    /// círculo: vale a distância do centro.
    pub fn apply_stick(range: Range, stick: Stick) -> Stick {
        let length = stick.x.hypot(stick.y);
        let scale = if length > 0. {
            range.apply(length) / length
        } else {
            0.
        };
        Stick {
            x: (stick.x * scale).clamp(-1., 1.),
            y: (stick.y * scale).clamp(-1., 1.),
        }
    }

    /// A leitura como ficaria com esta configuração.
    pub fn apply(&self, input: &Input) -> Input {
        let mut adjusted = input.clone();
        for (stick, range) in adjusted
            .sticks
            .iter_mut()
            .zip([self.left_stick, self.right_stick])
        {
            *stick = Self::apply_stick(range, *stick);
        }
        for (trigger, range) in adjusted
            .triggers
            .iter_mut()
            .zip([self.left_trigger, self.right_trigger])
        {
            *trigger = range.apply(*trigger);
        }
        adjusted
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Vazio só no perfil padrão, cujo nome é o do idioma.
    pub name: String,
    pub config: Config,
}

/// O resultado de trazer perfis de fora.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    /// Não couberam no limite.
    pub left_out: usize,
}

impl Profile {
    /// O padrão não pode ser excluído nem renomeado.
    pub fn is_default(&self) -> bool {
        self.name.is_empty()
    }
}

/// Os perfis de um controle, na ordem escolhida pelo usuário. Um deles é o
/// padrão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControllerProfiles {
    /// O identificador do controle.
    pub controller: String,
    /// O perfil em uso.
    pub selected: usize,
    pub profiles: Vec<Profile>,
}

impl Default for ControllerProfiles {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl ControllerProfiles {
    pub fn new(controller: String) -> Self {
        Self {
            controller,
            selected: 0,
            profiles: vec![Profile::default()],
        }
    }

    /// Corrige o que veio do arquivo.
    #[must_use]
    pub fn fixed(mut self) -> Self {
        self.profiles.truncate(MAX_PROFILES);
        if !self.profiles.iter().any(Profile::is_default) {
            self.profiles.truncate(MAX_PROFILES - 1);
            self.profiles.insert(0, Profile::default());
        }
        for profile in &mut self.profiles {
            profile.config = profile.config.fixed();
        }
        self.selected = self.selected.min(self.profiles.len() - 1);
        self
    }

    pub fn current(&self) -> &Profile {
        &self.profiles[self.selected.min(self.profiles.len() - 1)]
    }

    pub fn is_full(&self) -> bool {
        self.profiles.len() >= MAX_PROFILES
    }

    pub fn select(&mut self, index: usize) {
        if index < self.profiles.len() {
            self.selected = index;
        }
    }

    /// Cria um perfil com os valores padrão, chamado `base` e o primeiro número
    /// livre, e passa a usá-lo.
    pub fn create(&mut self, base: &str) {
        if self.is_full() {
            return;
        }
        let name = (2..)
            .map(|number| format!("{base} {number}"))
            .find(|name| self.profiles.iter().all(|profile| profile.name != *name))
            .unwrap_or_default();
        self.add(name, Config::default());
    }

    /// Copia o perfil `index` com o nome `name` e passa a usar a cópia.
    pub fn duplicate(&mut self, index: usize, name: &str) {
        if let Some(config) = self.profiles.get(index).map(|profile| profile.config)
            && !self.is_full()
        {
            self.add(name.chars().take(MAX_NAME).collect(), config);
        }
    }

    fn add(&mut self, name: String, config: Config) {
        self.profiles.push(Profile { name, config });
        self.selected = self.profiles.len() - 1;
    }

    /// Acrescenta os perfis de fora, sem trocar o que está em uso. Um perfil sem
    /// nome (um padrão intocado) ou igual a um existente é ignorado; um nome já
    /// usado ganha um número.
    pub fn import(&mut self, incoming: &[Profile]) -> Imported {
        let mut result = Imported::default();
        for profile in incoming {
            let name: String = profile.name.trim().chars().take(MAX_NAME).collect();
            let config = profile.config.fixed();
            let known = |other: &Profile| other.name == name && other.config == config;
            if name.is_empty() || self.profiles.iter().any(known) {
                continue;
            }
            if self.is_full() {
                result.left_out += 1;
                continue;
            }
            let taken = |name: &str| self.profiles.iter().any(|other| other.name == name);
            let name = if taken(&name) {
                (2..)
                    .map(|number| format!("{name} {number}"))
                    .find(|name| !taken(name))
                    .unwrap_or(name)
            } else {
                name
            };
            self.profiles.push(Profile { name, config });
            result.added += 1;
        }
        result
    }

    /// Falso se o nome está em branco ou o perfil não pode ser renomeado.
    pub fn rename(&mut self, index: usize, name: &str) -> bool {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        match self.profiles.get_mut(index) {
            Some(profile) if !profile.is_default() && !name.is_empty() => {
                profile.name = name;
                true
            }
            _ => false,
        }
    }

    pub fn remove(&mut self, index: usize) {
        if self.profiles.get(index).is_none_or(Profile::is_default) {
            return;
        }
        self.profiles.remove(index);
        // Excluído o que estava em uso, volta-se ao padrão.
        if self.selected == index {
            let default = self.profiles.iter().position(Profile::is_default);
            self.selected = default.unwrap_or(0);
        } else if self.selected > index {
            self.selected -= 1;
        }
    }

    /// Leva o perfil de `from` para a posição `to`. O perfil em uso continua o
    /// mesmo.
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from >= self.profiles.len() || to >= self.profiles.len() {
            return;
        }
        let profile = self.profiles.remove(from);
        self.profiles.insert(to, profile);
        self.selected = if self.selected == from {
            to
        } else if from < self.selected && to >= self.selected {
            self.selected - 1
        } else if from > self.selected && to <= self.selected {
            self.selected + 1
        } else {
            self.selected
        };
    }

    /// Devolve o perfil aos valores padrão.
    pub fn reset(&mut self, index: usize) {
        if let Some(profile) = self.profiles.get_mut(index) {
            profile.config = Config::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_stretches_the_useful_travel() {
        let range = Range { min: 20, max: 80 };
        assert_eq!(range.apply(0.1), 0.);
        assert!((range.apply(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(range.apply(0.9), 1.);
        assert_eq!(range.with_min(90).min, 79);
        assert_eq!(range.with_max(5).max, 21);
    }

    #[test]
    fn the_stick_dead_zone_is_a_circle() {
        let config = Config {
            left_stick: Range { min: 50, max: 100 },
            ..Config::default()
        };
        let input = Input {
            sticks: vec![Stick { x: 0.3, y: 0.3 }, Stick { x: 0.3, y: 0. }],
            ..Input::default()
        };
        let adjusted = config.apply(&input);
        assert_eq!(adjusted.sticks[0], Stick::default());
        assert!((adjusted.sticks[1].x - 0.3).abs() < 1e-6);
    }

    #[test]
    fn up_to_ten_profiles_with_unused_names() {
        let mut all = ControllerProfiles::new("a".into());
        for _ in 0..20 {
            all.create("Perfil");
        }
        assert_eq!(all.profiles.len(), MAX_PROFILES);
        assert_eq!(all.profiles[1].name, "Perfil 2");
        assert_eq!(all.selected, 9);

        all.remove(1);
        all.create("Perfil");
        assert_eq!(all.current().name, "Perfil 2");
    }

    #[test]
    fn importing_adds_without_repeating_or_passing_the_limit() {
        let mut all = ControllerProfiles::new("a".into());
        all.create("Perfil");
        let other = Config {
            left_stick: Range { min: 10, max: 100 },
            ..Config::default()
        };
        let incoming = [
            Profile::default(),
            all.profiles[1].clone(),
            Profile {
                name: "Perfil 2".into(),
                config: other,
            },
        ];
        assert_eq!(
            all.import(&incoming),
            Imported {
                added: 1,
                left_out: 0
            }
        );
        assert_eq!(all.profiles[2].name, "Perfil 2 2");
        assert_eq!(all.selected, 1);

        let many: Vec<Profile> = (0..10)
            .map(|number| Profile {
                name: format!("N{number}"),
                config: other,
            })
            .collect();
        assert_eq!(
            all.import(&many),
            Imported {
                added: 7,
                left_out: 3
            }
        );
    }

    #[test]
    fn reordering_keeps_the_profile_in_use_and_the_default_protected() {
        let mut all = ControllerProfiles::new("a".into());
        all.create("P");
        all.create("P");
        all.select(1);
        for (from, to) in [(0, 2), (2, 0), (1, 2), (0, 1)] {
            all.reorder(from, to);
            assert_eq!(all.current().name, "P 2", "{from} -> {to}");
        }
        all.reorder(0, 9);
        let at = all.profiles.iter().position(Profile::is_default).unwrap();
        all.remove(at);
        assert!(!all.rename(at, "Outro"));
        assert_eq!(all.profiles.len(), 3);

        all.select(0);
        all.remove(0);
        assert!(all.current().is_default());
    }

    #[test]
    fn the_default_profile_stays() {
        let mut all = ControllerProfiles::new("a".into());
        all.create("Perfil");
        assert!(!all.rename(0, "Outro"));
        assert!(!all.rename(1, "  "));
        assert!(all.rename(1, " FPS "));
        all.duplicate(1, "FPS (cópia)");
        all.select(1);
        all.remove(0);
        all.remove(1);
        assert_eq!(all.selected, 0);
        assert_eq!(all.profiles.len(), 2);
        assert_eq!(all.profiles[1].name, "FPS (cópia)");
    }

    #[test]
    fn a_hand_edited_file_is_corrected() {
        let broken = ControllerProfiles {
            controller: "a".into(),
            selected: 7,
            profiles: vec![Profile {
                name: String::new(),
                config: Config {
                    left_trigger: Range { min: 200, max: 0 },
                    ..Config::default()
                },
            }],
        };
        let fixed = broken.fixed();
        assert_eq!(fixed.selected, 0);
        assert_eq!(
            fixed.current().config.left_trigger,
            Range { min: 0, max: 1 }
        );
    }
}
