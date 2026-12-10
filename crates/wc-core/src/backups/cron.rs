//! Validação das cinco partes de uma expressão cron.

use std::ops::RangeInclusive;

use super::clock::LocalTime;

/// Minuto, hora, dia do mês, mês e dia da semana (0 e 7 são domingo).
const RANGES: [RangeInclusive<u8>; 5] = [0..=59, 0..=23, 1..=31, 1..=12, 0..=7];
pub const FIELDS: usize = RANGES.len();

/// As cinco partes de `expression`, separadas por um espaço. Uma parte que falta
/// vem vazia.
pub fn fields(expression: &str) -> [&str; FIELDS] {
    let mut parts = expression.split(' ');
    std::array::from_fn(|_| parts.next().unwrap_or_default())
}

/// Aceita `*`, número, intervalo `a-b`, passo `*/n` ou `a-b/n` e listas com
/// vírgula.
pub fn is_valid_field(index: usize, field: &str) -> bool {
    let Some(range) = RANGES.get(index) else {
        return false;
    };
    let digits = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse::<u8>().ok())
            .flatten()
    };
    let number = |text: &str| digits(text).filter(|value| range.contains(value));
    field.split(',').all(|item| {
        let (base, step) = match item.split_once('/') {
            Some((base, step)) => (base, Some(step)),
            None => (item, None),
        };
        if step.is_some_and(|step| !digits(step).is_some_and(|step| step > 0)) {
            return false;
        }
        match base.split_once('-') {
            Some((start, end)) => matches!(
                (number(start), number(end)),
                (Some(start), Some(end)) if start <= end
            ),
            None => base == "*" || (step.is_none() && number(base).is_some()),
        }
    })
}

pub fn is_valid(expression: &str) -> bool {
    expression.split(' ').count() == FIELDS
        && fields(expression)
            .iter()
            .enumerate()
            .all(|(index, field)| is_valid_field(index, field))
}

/// Se a expressão pede uma execução no minuto de `time`. Como no cron, com dia
/// do mês e dia da semana restritos ao mesmo tempo, basta um dos dois.
pub fn matches(expression: &str, time: LocalTime) -> bool {
    if !is_valid(expression) {
        return false;
    }
    let [minute, hour, day, month, weekday] = fields(expression);
    let day_matches = field_matches(2, day, time.day);
    let today = time.weekday();
    // Domingo pode ser escrito 0 ou 7.
    let weekday_matches =
        field_matches(4, weekday, today) || (today == 0 && field_matches(4, weekday, 7));
    let either = !day.starts_with('*') && !weekday.starts_with('*');

    field_matches(0, minute, time.minute)
        && field_matches(1, hour, time.hour)
        && field_matches(3, month, time.month)
        && if either {
            day_matches || weekday_matches
        } else {
            day_matches && weekday_matches
        }
}

/// Se `value` está em um campo já validado.
fn field_matches(index: usize, field: &str, value: u8) -> bool {
    let range = &RANGES[index];
    field.split(',').any(|item| {
        let (base, step) = item.split_once('/').unwrap_or((item, "1"));
        let number = |text: &str| text.parse::<u8>().ok();
        let (start, end) = match base.split_once('-') {
            Some((start, end)) => (number(start), number(end)),
            None if base == "*" => (Some(*range.start()), Some(*range.end())),
            None => (number(base), number(base)),
        };
        let (Some(start), Some(end), Some(step)) = (start, end, number(step)) else {
            return false;
        };
        (start..=end).contains(&value) && (value - start).is_multiple_of(step)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_expressions_are_accepted() {
        for expression in [
            "* * * * *",
            "*/15 * * * *",
            "0 */6 * * *",
            "30 8,20 1-15 */2 1-5",
            "0 0 31 12 7",
        ] {
            assert!(is_valid(expression), "{expression}");
        }
    }

    #[test]
    fn a_minute_matches_what_the_expression_asks() {
        // Segunda-feira, 7 de dezembro de 2026.
        let at = |hour, minute| LocalTime {
            year: 2026,
            month: 12,
            day: 7,
            hour,
            minute,
            second: 0,
        };
        assert!(matches("*/15 * * * *", at(3, 45)));
        assert!(!matches("*/15 * * * *", at(3, 46)));
        assert!(matches("0 */6 * * *", at(18, 0)));
        assert!(matches("0 20 * * *", at(20, 0)));
        assert!(!matches("0 20 * * 0", at(20, 0)));
        assert!(matches("0 20 * * 1-5", at(20, 0)));
        assert!(!matches("0 20 1 * *", at(20, 0)));
        // Dia 1 ou segunda-feira.
        assert!(matches("0 20 1 * 1", at(20, 0)));
        let sunday = LocalTime {
            day: 6,
            ..at(20, 0)
        };
        assert!(matches("0 20 * * 7", sunday));
    }

    #[test]
    fn wrong_expressions_are_refused() {
        for expression in [
            "",
            "* * * *",
            "* * * * * *",
            "60 * * * *",
            "* 24 * * *",
            "* * 0 * *",
            "* * * 13 *",
            "* * * * 8",
            "5-1 * * * *",
            "*/0 * * * *",
            "5/2 * * * *",
            "+5 * * * *",
            "a * * * *",
            "1, * * * *",
        ] {
            assert!(!is_valid(expression), "{expression}");
        }
    }
}
