use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct VillageInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub tamil_name: &'static str,
    pub society_code: &'static str,
    pub district: &'static str,
    pub default_username: &'static str,
    #[serde(skip_serializing)]
    pub default_password: &'static str,
}

pub const VILLAGES: &[VillageInfo] = &[
    VillageInfo {
        id: "thirumanagalam",
        name: "Thirumanagalam",
        tamil_name: "திருமங்கலம்",
        society_code: "MD-THM-01",
        district: "Madurai",
        default_username: "thirumanagalam",
        default_password: "Aavin@Thm2026",
    },
    VillageInfo {
        id: "melur",
        name: "Melur",
        tamil_name: "மேலூர்",
        society_code: "MD-MLR-02",
        district: "Madurai",
        default_username: "melur",
        default_password: "Aavin@Mlr2026",
    },
    VillageInfo {
        id: "usilampatti",
        name: "Usilampatti",
        tamil_name: "உசிலம்பட்டி",
        society_code: "MD-USL-03",
        district: "Madurai",
        default_username: "usilampatti",
        default_password: "Aavin@Usl2026",
    },
    VillageInfo {
        id: "chelampatti",
        name: "Chelampatti",
        tamil_name: "செல்லம்பட்டி",
        society_code: "MD-CLP-04",
        district: "Madurai",
        default_username: "chelampatti",
        default_password: "Aavin@Clp2026",
    },
    VillageInfo {
        id: "vadipati",
        name: "Vadipati",
        tamil_name: "வாடிப்பட்டி",
        society_code: "MD-VDP-05",
        district: "Madurai",
        default_username: "vadipati",
        default_password: "Aavin@Vdp2026",
    },
];

pub fn find_village(id: &str) -> Option<&'static VillageInfo> {
    VILLAGES.iter().find(|v| v.id == id)
}

#[derive(Debug, Clone, Serialize)]
pub struct ColumnMeta {
    pub column_no: u8,
    pub key: &'static str,
    pub label: &'static str,
    pub tamil_label: &'static str,
    pub section: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    #[serde(skip_serializing)]
    pub aliases: &'static [&'static str],
}

pub const CORE_COLUMNS: &[ColumnMeta] = &[
    ColumnMeta {
        column_no: 1,
        key: "sl_no",
        label: "Sl. No.",
        tamil_label: "வ.எண்",
        section: "core",
        category: "Member Identity",
        description: "Serial number in the village register",
        aliases: &["sl. no.", "sl no", "slno", "s.no", "sno", "serial", "வ.எண்", "வ எண்"],
    },
    ColumnMeta {
        column_no: 2,
        key: "member_number",
        label: "Member Number",
        tamil_label: "உறுப்பினர் எண்",
        section: "core",
        category: "Member Identity",
        description: "Society member ID number",
        aliases: &["member number", "member no", "member id", "mem no", "உறுப்பினர் எண்"],
    },
    ColumnMeta {
        column_no: 3,
        key: "member_name",
        label: "Member Name",
        tamil_label: "உறுப்பினர் பெயர்",
        section: "core",
        category: "Member Identity",
        description: "Full name of the dairy producer member",
        aliases: &["member name", "name", "producer name", "உறுப்பினர் பெயர்"],
    },
    ColumnMeta {
        column_no: 4,
        key: "milk_quantity_liters",
        label: "Quantity of Milk Poured",
        tamil_label: "ஊற்றிய பாலின் அளவு (லி)",
        section: "core",
        category: "Milk Procurement",
        description: "Total milk quantity poured (Liters)",
        aliases: &["quantity of milk poured", "milk poured", "milk quantity", "qty of milk", "milk qty", "milk liters", "liters"],
    },
    ColumnMeta {
        column_no: 5,
        key: "milch_animals_in_milk",
        label: "Number of Milch Animals – In Milk",
        tamil_label: "கறவைகளின் எண்ணிக்கை - கறவையில் உள்ளது",
        section: "core",
        category: "Herd Status",
        description: "Active lactating milch animals",
        aliases: &["in milk", "milch animals in milk", "animals in milk", "கறவையில் உள்ளது"],
    },
    ColumnMeta {
        column_no: 6,
        key: "milch_animals_dry",
        label: "Number of Milch Animals – Dry",
        tamil_label: "கறவைகளின் எண்ணிக்கை - வற்றது",
        section: "core",
        category: "Herd Status",
        description: "Dry milch animals currently non-lactating",
        aliases: &["dry", "milch animals dry", "animals dry", "வற்றது"],
    },
];

pub const SERVICE_COLUMNS: &[ColumnMeta] = &[
    ColumnMeta {
        column_no: 7,
        key: "kcc_loan",
        label: "KCC Loan",
        tamil_label: "கிசான் கடன் அட்டை (KCC)",
        section: "services",
        category: "Loans & Financial",
        description: "Kisan Credit Card Loan",
        aliases: &["kcc loan", "kcc", "kisan credit card"],
    },
    ColumnMeta {
        column_no: 8,
        key: "milk_testing",
        label: "Milk Testing",
        tamil_label: "பால் பரிசோதனை",
        section: "services",
        category: "Procurement & Quality",
        description: "Fat/SNF & quality milk testing service",
        aliases: &["milk testing", "testing"],
    },
    ColumnMeta {
        column_no: 9,
        key: "spot_acknowledgement",
        label: "Spot Acknowledgement",
        tamil_label: "உடனடி ஒப்புகைச் சீட்டு",
        section: "services",
        category: "Procurement & Quality",
        description: "Instant spot acknowledgement slip at society",
        aliases: &["spot acknowledgement", "spot acknowledgment", "spot ack"],
    },
    ColumnMeta {
        column_no: 10,
        key: "mini_dairy",
        label: "Mini Dairy",
        tamil_label: "சிறு பால் பண்ணை",
        section: "services",
        category: "Infrastructure & Equipment",
        description: "Mini Dairy unit setup or assistance",
        aliases: &["mini dairy"],
    },
    ColumnMeta {
        column_no: 11,
        key: "milch_animal_loan",
        label: "Milch Animal Loan",
        tamil_label: "கறவை மாடு கடன்",
        section: "services",
        category: "Loans & Financial",
        description: "Loan assistance for purchasing milch animals",
        aliases: &["milch animal loan", "animal loan"],
    },
    ColumnMeta {
        column_no: 12,
        key: "fma",
        label: "FMA",
        tamil_label: "தீவன மேலாண்மை / நிதி உதவி (FMA)",
        section: "services",
        category: "Loans & Financial",
        description: "Fodder Management Assistance / Financial Assistance",
        aliases: &["fma", "fodder management assistance", "financial assistance"],
    },
    ColumnMeta {
        column_no: 13,
        key: "fodder_slip",
        label: "Fodder Slip",
        tamil_label: "பசுந்தீவனச் சீட்டு",
        section: "services",
        category: "Feed & Fodder",
        description: "Fodder slip / green fodder distribution",
        aliases: &["fodder slip", "fodder"],
    },
    ColumnMeta {
        column_no: 14,
        key: "cattle_feed",
        label: "Cattle Feed",
        tamil_label: "கால்நடைத் தீவனம்",
        section: "services",
        category: "Feed & Fodder",
        description: "Aavin balanced cattle feed supply",
        aliases: &["cattle feed", "feed"],
    },
    ColumnMeta {
        column_no: 15,
        key: "mineral_mixture",
        label: "Mineral Mixture",
        tamil_label: "தாது உப்புக் கலவை",
        section: "services",
        category: "Feed & Fodder",
        description: "Chelated / standard mineral mixture supplement",
        aliases: &["mineral mixture", "mineral"],
    },
    ColumnMeta {
        column_no: 16,
        key: "silage",
        label: "Silage",
        tamil_label: "ஊறுகாய் புல் (Silage)",
        section: "services",
        category: "Feed & Fodder",
        description: "Silage fodder distribution",
        aliases: &["silage"],
    },
    ColumnMeta {
        column_no: 17,
        key: "cattle_insurance",
        label: "Cattle Insurance",
        tamil_label: "கால்நடை காப்பீடு",
        section: "services",
        category: "Insurance & Welfare",
        description: "Livestock / cattle insurance coverage",
        aliases: &["cattle insurance", "livestock insurance"],
    },
    ColumnMeta {
        column_no: 18,
        key: "artificial_insemination",
        label: "Artificial Insemination",
        tamil_label: "செயற்கை கருவூட்டல்",
        section: "services",
        category: "Veterinary & Breeding",
        description: "AI breeding service for milch animals",
        aliases: &["artificial insemination", "insemination", "ai"],
    },
    ColumnMeta {
        column_no: 19,
        key: "veterinary_door_step_medicines",
        label: "Veterinary Door Step Service Medicines",
        tamil_label: "நடமாடும் கால்நடை மருத்துவ சேவை",
        section: "services",
        category: "Veterinary & Breeding",
        description: "Doorstep veterinary medicines & treatment",
        aliases: &["veterinary door step", "door step", "veterinary", "medicines"],
    },
    ColumnMeta {
        column_no: 20,
        key: "bonus",
        label: "Bonus",
        tamil_label: "போனஸ்",
        section: "services",
        category: "Loans & Financial",
        description: "Producer milk incentive / annual bonus",
        aliases: &["bonus"],
    },
    ColumnMeta {
        column_no: 21,
        key: "tanii_infertility_treatment",
        label: "TANII Infertility Treatment",
        tamil_label: "டானி மலட்டுத்தன்மை சிகிச்சை (TANII)",
        section: "services",
        category: "Veterinary & Breeding",
        description: "Tamil Nadu Innovation Initiatives infertility camp & care",
        aliases: &["tanii", "infertility treatment", "tamil nadu innovation"],
    },
    ColumnMeta {
        column_no: 22,
        key: "farmers_training",
        label: "Farmers Training",
        tamil_label: "விவசாயிகள் பயிற்சி",
        section: "services",
        category: "Training & Programs",
        description: "Dairy husbandry & clean milk training",
        aliases: &["farmers training", "training"],
    },
    ColumnMeta {
        column_no: 23,
        key: "nddb",
        label: "NDDB",
        tamil_label: "தேசிய பால்வள மேம்பாட்டு வாரியம் (NDDB)",
        section: "services",
        category: "Training & Programs",
        description: "National Dairy Development Board program support",
        aliases: &["nddb", "national dairy development board"],
    },
    ColumnMeta {
        column_no: 24,
        key: "best_producers_award",
        label: "Best Producers Award",
        tamil_label: "சிறந்த பால் உற்பத்தியாளர் விருது",
        section: "services",
        category: "Training & Programs",
        description: "Union / Federation Best Producers Award",
        aliases: &["best producers award", "best producer", "award"],
    },
    ColumnMeta {
        column_no: 25,
        key: "unlabeled_col_25",
        label: "Column 25 (Blank / Unlabeled)",
        tamil_label: "நெடுவரிசை 25 (குறிப்பு)",
        section: "services",
        category: "Other / Custom",
        description: "Reserved / Unlabeled Column 25 from source register",
        aliases: &["col 25", "column 25", "unlabeled", "blank", "other"],
    },
    ColumnMeta {
        column_no: 26,
        key: "chaff_cutter",
        label: "Chaff Cutter",
        tamil_label: "தீவன வெட்டும் இயந்திரம்",
        section: "services",
        category: "Infrastructure & Equipment",
        description: "Chaff cutter equipment subsidy / supply",
        aliases: &["chaff cutter"],
    },
    ColumnMeta {
        column_no: 27,
        key: "cattle_shed",
        label: "Cattle Shed",
        tamil_label: "மாட்டுத் தொழுவம்",
        section: "services",
        category: "Infrastructure & Equipment",
        description: "Cattle shed construction / improvement support",
        aliases: &["cattle shed", "shed"],
    },
    ColumnMeta {
        column_no: 28,
        key: "milking_machine",
        label: "Milking Machine",
        tamil_label: "பால் கறக்கும் இயந்திரம்",
        section: "services",
        category: "Infrastructure & Equipment",
        description: "Automated milking machine subsidy / supply",
        aliases: &["milking machine"],
    },
    ColumnMeta {
        column_no: 29,
        key: "anna_insurance",
        label: "Anna Insurance",
        tamil_label: "அண்ணா காப்பீட்டுத் திட்டம்",
        section: "services",
        category: "Insurance & Welfare",
        description: "Anna Marumalarchi / Producer Welfare Insurance",
        aliases: &["anna insurance"],
    },
    ColumnMeta {
        column_no: 30,
        key: "animal_health_camp",
        label: "Animal Health Camp",
        tamil_label: "கால்நடை மருத்துவ முகாம்",
        section: "services",
        category: "Veterinary & Breeding",
        description: "Village animal health & vaccination camp",
        aliases: &["animal health camp", "health camp"],
    },
];

pub fn all_columns() -> Vec<&'static ColumnMeta> {
    CORE_COLUMNS.iter().chain(SERVICE_COLUMNS.iter()).collect()
}

pub fn match_column_by_header(header: &str, col_index_1_based: usize) -> Option<&'static ColumnMeta> {
    let normalized = header
        .trim()
        .to_lowercase()
        .replace(['\n', '\r', '_', '-', '–', '—', '(', ')', '/', ':'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    if normalized.is_empty() {
        return all_columns()
            .into_iter()
            .find(|c| c.column_no as usize == col_index_1_based);
    }

    // Check explicit prefix like "25." or exact label/tamil match first
    for col in all_columns() {
        let label_lc = col
            .label
            .to_lowercase()
            .replace(['-', '–', '—', '(', ')', '/'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if normalized == label_lc
            || normalized == col.key
            || normalized == col.column_no.to_string()
            || normalized == col.tamil_label.to_lowercase()
            || normalized.starts_with(&format!("{}.", col.column_no))
            || normalized.starts_with(&format!("{} ", col.column_no))
        {
            return Some(col);
        }
    }

    // Match by aliases (prefer longer alias matches first to avoid "ai" matching "dairy")
    let mut best: Option<(&'static ColumnMeta, usize)> = None;
    for col in all_columns() {
        for alias in col.aliases {
            let alias_lc = alias.to_lowercase();
            let matched = if alias_lc.len() <= 3 {
                normalized.split(|c: char| !c.is_alphanumeric()).any(|tok| tok == alias_lc)
            } else {
                normalized.contains(&alias_lc)
            };
            if matched {
                let score = alias_lc.len();
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((col, score));
                }
            }
        }
    }
    best.map(|(c, _)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_has_five_villages_and_thirty_columns() {
        assert_eq!(VILLAGES.len(), 5);
        assert_eq!(CORE_COLUMNS.len(), 6);
        assert_eq!(SERVICE_COLUMNS.len(), 24);
        assert_eq!(all_columns().len(), 30);

        for (idx, col) in all_columns().iter().enumerate() {
            assert_eq!(col.column_no as usize, idx + 1);
        }
    }

    #[test]
    fn matches_english_tamil_and_blank_col_25() {
        assert_eq!(
            match_column_by_header("வ.எண்", 1).map(|c| c.key),
            Some("sl_no")
        );
        assert_eq!(
            match_column_by_header("உறுப்பினர் பெயர்", 3).map(|c| c.key),
            Some("member_name")
        );
        assert_eq!(
            match_column_by_header("Number of Milch Animals – In Milk", 5).map(|c| c.key),
            Some("milch_animals_in_milk")
        );
        assert_eq!(
            match_column_by_header("TANII Infertility Treatment", 21).map(|c| c.key),
            Some("tanii_infertility_treatment")
        );
        assert_eq!(
            match_column_by_header("", 25).map(|c| c.key),
            Some("unlabeled_col_25")
        );
    }
}
