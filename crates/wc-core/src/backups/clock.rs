//! A hora local, informada pelo sistema através do app.

/// Um instante no fuso do usuário.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Quem sabe que horas são.
pub type Clock = fn() -> LocalTime;

impl LocalTime {
    /// 0 é domingo, como no cron.
    pub fn weekday(self) -> u8 {
        // Método de Sakamoto.
        const OFFSETS: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let year = u32::from(self.year) - u32::from(self.month < 3);
        let offset = OFFSETS[usize::from(self.month.clamp(1, 12) - 1)];
        let days = year + year / 4 - year / 100 + year / 400 + offset + u32::from(self.day);
        (days % 7) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays_follow_the_calendar() {
        let day = |year, month, day| {
            LocalTime {
                year,
                month,
                day,
                ..LocalTime::default()
            }
            .weekday()
        };
        assert_eq!(day(2026, 12, 6), 0);
        assert_eq!(day(2026, 12, 7), 1);
        assert_eq!(day(2024, 2, 29), 4);
        assert_eq!(day(2027, 1, 1), 5);
    }
}
