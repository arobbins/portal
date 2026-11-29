const ZERO_DECIMAL: &[&str] = &[
    "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "vnd", "vuv",
    "xaf", "xof", "xpf",
];
const THREE_DECIMAL: &[&str] = &["bhd", "jod", "kwd", "omr", "tnd"];

fn minor_units(currency: &str) -> u32 {
    if ZERO_DECIMAL.contains(&currency) {
        0
    } else if THREE_DECIMAL.contains(&currency) {
        3
    } else {
        2
    }
}

fn split_amount(amount: i64, units: u32) -> (i64, i64) {
    let scale = 10_i64.pow(units);
    (amount / scale, amount % scale)
}

pub(super) fn money(amount: i64, currency: &str) -> String {
    let units = minor_units(currency);
    let (whole, fraction) = split_amount(amount, units);
    let number = if fraction == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{fraction:0width$}", width = units as usize)
    };
    match currency {
        "usd" => format!("${number}"),
        "eur" => format!("€{number}"),
        "gbp" => format!("£{number}"),
        other => format!("{number} {}", other.to_uppercase()),
    }
}

pub(super) fn decimal_amount(amount: i64, currency: &str) -> String {
    let units = minor_units(currency);
    let (whole, fraction) = split_amount(amount, units);
    match units {
        0 => whole.to_string(),
        width => format!("{whole}.{fraction:0width$}", width = width as usize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_show_cents_only_when_there_are_some() {
        assert_eq!(money(1200, "usd"), "$12");
        assert_eq!(money(1250, "usd"), "$12.50");
        assert_eq!(money(900, "chf"), "9 CHF");
    }

    #[test]
    fn amounts_follow_the_currencys_minor_units() {
        assert_eq!(money(1200, "jpy"), "1200 JPY");
        assert_eq!(money(12345, "kwd"), "12.345 KWD");
        assert_eq!(money(12000, "kwd"), "12 KWD");
        assert_eq!(decimal_amount(1200, "jpy"), "1200");
        assert_eq!(decimal_amount(12345, "kwd"), "12.345");
        assert_eq!(decimal_amount(1205, "usd"), "12.05");
        assert_eq!(minor_units("bif"), 0);
        assert_eq!(minor_units("omr"), 3);
        assert_eq!(minor_units("eur"), 2);
    }
}
