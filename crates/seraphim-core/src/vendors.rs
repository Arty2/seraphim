//! PNP manufacturer ids (EDID bytes 8–9) for common monitor and panel makers.
//! Unknown ids show as the bare three letters.

/// (PNP id, short brand, full name)
const VENDORS: &[(&str, &str, &str)] = &[
    ("ACI", "ASUS", "ASUSTeK Computer Inc."),
    ("ACR", "Acer", "Acer Inc."),
    ("AOC", "AOC", "AOC International"),
    ("APP", "Apple", "Apple Inc."),
    ("AUO", "AUO", "AU Optronics"),
    ("AUS", "ASUS", "ASUSTeK Computer Inc."),
    ("BNQ", "BenQ", "BenQ Corporation"),
    ("BOE", "BOE", "BOE Technology"),
    ("CMN", "Innolux", "Chimei Innolux"),
    ("CSO", "CSOT", "China Star Optoelectronics"),
    ("DEL", "Dell", "Dell Inc."),
    ("ENC", "EIZO", "EIZO Corporation"),
    ("FUS", "Fujitsu", "Fujitsu"),
    ("GBT", "Gigabyte", "Gigabyte Technology"),
    ("GGL", "Google", "Google"),
    ("GSM", "LG", "LG Electronics"),
    ("HKC", "HKC", "HKC Corporation"),
    ("HPN", "HP", "HP Inc."),
    ("HSD", "HannStar", "HannStar Display"),
    ("HWP", "HP", "Hewlett-Packard"),
    ("IVM", "iiyama", "iiyama"),
    ("IVO", "InfoVision", "InfoVision Optoelectronics"),
    ("LEN", "Lenovo", "Lenovo Group"),
    ("LGD", "LG Display", "LG Display"),
    ("MSI", "MSI", "Micro-Star International"),
    ("NEC", "NEC", "NEC Corporation"),
    ("PHL", "Philips", "Philips"),
    ("SAM", "Samsung", "Samsung Electronics"),
    ("SDC", "Samsung Display", "Samsung Display"),
    ("SHP", "Sharp", "Sharp Corporation"),
    ("SNY", "Sony", "Sony Corporation"),
    ("TMA", "Tianma", "Tianma Microelectronics"),
    ("TSB", "Toshiba", "Toshiba"),
    ("VIZ", "Vizio", "Vizio"),
    ("VSC", "ViewSonic", "ViewSonic Corporation"),
    ("XMI", "Xiaomi", "Xiaomi"),
];

/// Short maker name for a PNP id ("DEL" → "Dell").
pub fn short_name(pnp: &str) -> Option<&'static str> {
    VENDORS.iter().find(|v| v.0 == pnp).map(|v| v.1)
}

/// Full maker name for a PNP id ("DEL" → "Dell Inc.").
pub fn long_name(pnp: &str) -> Option<&'static str> {
    VENDORS.iter().find(|v| v.0 == pnp).map(|v| v.2)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sorted_and_unique() {
        let ids: Vec<_> = super::VENDORS.iter().map(|v| v.0).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids, sorted);
        assert_eq!(super::short_name("GSM"), Some("LG"));
    }
}
