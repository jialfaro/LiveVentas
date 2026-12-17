//! Fecha civil de un informe. El adaptador resuelve sus límites de día en Lima.
#[derive(Clone, Copy)]
pub struct ReportDay {
    year: u16,
    month: u8,
    day: u8,
}

impl ReportDay {
    pub fn parse(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 10
            || bytes[4] != b'-'
            || bytes[7] != b'-'
            || !bytes
                .iter()
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
        {
            return None;
        }
        let year: u16 = value[..4].parse().ok()?;
        let month: u8 = value[5..7].parse().ok()?;
        let day: u8 = value[8..].parse().ok()?;
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let max = match month {
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => return None,
        };
        (year != 0 && (1..=max).contains(&day)).then_some(Self { year, month, day })
    }
}

impl std::fmt::Display for ReportDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_civil_days_only() {
        assert_eq!(
            ReportDay::parse("2024-02-29").unwrap().to_string(),
            "2024-02-29"
        );
        for value in [
            "2026-02-29",
            "2026-06-31",
            "1900-02-29",
            "0000-01-01",
            "2026-2-01",
            "２０２６-01-01",
            "2026-12-01T00:00Z",
        ] {
            assert!(ReportDay::parse(value).is_none());
        }
        assert!(ReportDay::parse("2000-02-29").is_some());
    }
}
