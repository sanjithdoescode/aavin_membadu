use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use mongodb::bson::{doc, oid::ObjectId};

use crate::{
    auth::hash_password,
    db::Db,
    error::AppError,
    models::{
        normalize_services_sparse, BmcDoc, CustomSchemeDoc, DistrictDoc, MemberRecordDoc,
        MilkSocietyDoc, ServiceEntry, UnionDoc, VillageDoc, VillageUserDoc,
    },
    schema::{
        DEFAULT_BMCS, DEFAULT_DISTRICT_CODE, DEFAULT_DISTRICT_NAME, DEFAULT_DISTRICT_TAMIL,
        DEFAULT_MILK_SOCIETIES, DEFAULT_UNION_CODE, DEFAULT_UNION_NAME, VILLAGES,
    },
};

struct SeedProducer {
    name: &'static str,
    milk: f64,
    in_milk: u32,
    dry: u32,
    sheet: &'static str,
    services: &'static [(&'static str, &'static str)],
    remarks: Option<&'static str>,
}

fn village_prefix(village_id: &str) -> &'static str {
    match village_id {
        "thirumanagalam" => "THM",
        "melur" => "MLR",
        "usilampatti" => "USL",
        "chelampatti" => "CLP",
        "vadipati" => "VDP",
        _ => "AAV",
    }
}

fn village_producers(village_id: &str) -> Vec<SeedProducer> {
    match village_id {
        "thirumanagalam" => vec![
            SeedProducer {
                name: "M. Karuppasamy",
                milk: 142.5,
                in_milk: 5,
                dry: 1,
                sheet: "Q1 Procurement Register.xlsx",
                services: &[
                    ("kcc_loan", "₹75,000"),
                    ("milk_testing", "Fat 4.6% / SNF 8.5%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "4 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("cattle_insurance", "5 Cows"),
                    ("artificial_insemination", "2 Services"),
                    ("bonus", "₹4,200"),
                    ("best_producers_award", "Union Merit"),
                    ("milking_machine", "1 Unit (50% Subsidy)"),
                ],
                remarks: Some("Lead milk supplier – morning & evening shifts"),
            },
            SeedProducer {
                name: "S. Meenakshi Sundaram",
                milk: 98.0,
                in_milk: 4,
                dry: 1,
                sheet: "Q1 Procurement Register.xlsx",
                services: &[
                    ("milk_testing", "Fat 4.4%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹1,20,000"),
                    ("fodder_slip", "CO-4 Green Fodder"),
                    ("cattle_feed", "3 Bags"),
                    ("veterinary_door_step_medicines", "Deworming & Tonic"),
                    ("bonus", "₹2,950"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "R. Muthulakshmi",
                milk: 168.4,
                in_milk: 6,
                dry: 2,
                sheet: "Scheme & Subsidy Sheet.xlsx",
                services: &[
                    ("kcc_loan", "₹90,000"),
                    ("milk_testing", "Fat 4.8%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "6-Cow Unit"),
                    ("fma", "₹18,000"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "6 Bags"),
                    ("mineral_mixture", "3 kg"),
                    ("silage", "200 kg"),
                    ("cattle_insurance", "6 Cows"),
                    ("bonus", "₹5,400"),
                    ("best_producers_award", "Federation Nominee"),
                    ("chaff_cutter", "Motorized"),
                    ("cattle_shed", "Approved"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: Some("Model Mini Dairy farm under Thirumanagalam society"),
            },
            SeedProducer {
                name: "K. Pandian",
                milk: 54.2,
                in_milk: 2,
                dry: 1,
                sheet: "Q1 Procurement Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "2 Bags"),
                    ("artificial_insemination", "1 Service"),
                    ("animal_health_camp", "Vaccinated"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "P. Alagarsamy",
                milk: 82.6,
                in_milk: 3,
                dry: 0,
                sheet: "Society Master Sheet.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹65,000"),
                    ("cattle_feed", "3 Bags"),
                    ("mineral_mixture", "1 kg"),
                    ("tanii_infertility_treatment", "1 Cow Treated"),
                    ("farmers_training", "Clean Milk Batch"),
                    ("bonus", "₹2,400"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "V. Selvarani",
                milk: 39.5,
                in_milk: 2,
                dry: 2,
                sheet: "Society Master Sheet.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fma", "₹10,000"),
                    ("cattle_feed", "1 Bag"),
                    ("veterinary_door_step_medicines", "Calcium Kit"),
                    ("tanii_infertility_treatment", "Follow-up"),
                    ("anna_insurance", "Enrolled"),
                ],
                remarks: Some("2 dry heifers expected to calve next month"),
            },
            SeedProducer {
                name: "T. Muruganandam",
                milk: 114.0,
                in_milk: 4,
                dry: 1,
                sheet: "Scheme & Subsidy Sheet.xlsx",
                services: &[
                    ("kcc_loan", "₹60,000"),
                    ("milk_testing", "Fat 4.5%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "4 Bags"),
                    ("silage", "150 kg"),
                    ("cattle_insurance", "4 Cows"),
                    ("nddb", "Ration Balancing"),
                    ("chaff_cutter", "Manual-cum-Power"),
                    ("bonus", "₹3,300"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "A. Jeyalakshmi",
                milk: 64.8,
                in_milk: 3,
                dry: 1,
                sheet: "Q1 Procurement Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("fodder_slip", "Issued"),
                    ("mineral_mixture", "2 kg"),
                    ("artificial_insemination", "2 Services"),
                    ("farmers_training", "Completed"),
                    ("anna_insurance", "Active"),
                    ("unlabeled_col_25", "Evening route B"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "N. Balasubramanian",
                milk: 28.0,
                in_milk: 1,
                dry: 1,
                sheet: "Society Master Sheet.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("cattle_feed", "1 Bag"),
                    ("animal_health_camp", "FMD Vaccine"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "G. Packiyam",
                milk: 76.5,
                in_milk: 3,
                dry: 0,
                sheet: "Scheme & Subsidy Sheet.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹80,000"),
                    ("cattle_feed", "2 Bags"),
                    ("cattle_insurance", "3 Cows"),
                    ("veterinary_door_step_medicines", "Mastitis Care"),
                    ("bonus", "₹2,100"),
                    ("cattle_shed", "Flooring Grant"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "D. Ramachandran",
                milk: 129.0,
                in_milk: 5,
                dry: 1,
                sheet: "Q1 Procurement Register.xlsx",
                services: &[
                    ("kcc_loan", "₹85,000"),
                    ("milk_testing", "Fat 4.7%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "Active"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("silage", "100 kg"),
                    ("nddb", "Fodder Demo"),
                    ("bonus", "₹3,850"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "L. Anitha",
                milk: 48.2,
                in_milk: 2,
                dry: 0,
                sheet: "Society Master Sheet.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("fodder_slip", "Issued"),
                    ("artificial_insemination", "1 Service"),
                    ("farmers_training", "Women Dairy SHG"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
        ],
        "melur" => vec![
            SeedProducer {
                name: "P. Chockalingam",
                milk: 156.0,
                in_milk: 6,
                dry: 1,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("kcc_loan", "₹1,00,000"),
                    ("milk_testing", "Fat 4.7%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "Active"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "3 kg"),
                    ("cattle_insurance", "6 Cows"),
                    ("bonus", "₹4,900"),
                    ("best_producers_award", "Union 1st Prize"),
                    ("milking_machine", "Installed"),
                ],
                remarks: Some("Highest daily collection in Melur block"),
            },
            SeedProducer {
                name: "K. Saraswathi",
                milk: 91.5,
                in_milk: 4,
                dry: 1,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹70,000"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "3 Bags"),
                    ("artificial_insemination", "2 Services"),
                    ("anna_insurance", "Active"),
                    ("bonus", "₹2,750"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "M. Velmurugan",
                milk: 118.2,
                in_milk: 4,
                dry: 2,
                sheet: "Melur Subsidy Batch.xlsx",
                services: &[
                    ("kcc_loan", "₹55,000"),
                    ("milk_testing", "Daily"),
                    ("fma", "₹15,000"),
                    ("cattle_feed", "4 Bags"),
                    ("silage", "250 kg"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("chaff_cutter", "Supplied"),
                    ("cattle_shed", "Sanctioned"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "S. Rajeswari",
                milk: 63.4,
                in_milk: 3,
                dry: 0,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mineral_mixture", "2 kg"),
                    ("tanii_infertility_treatment", "Completed"),
                    ("farmers_training", "Attended"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "R. Periyasamy",
                milk: 44.0,
                in_milk: 2,
                dry: 1,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "2 Bags"),
                    ("cattle_insurance", "2 Cows"),
                    ("animal_health_camp", "Vaccinated"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "V. Thangamani",
                milk: 134.8,
                in_milk: 5,
                dry: 1,
                sheet: "Melur Subsidy Batch.xlsx",
                services: &[
                    ("kcc_loan", "₹80,000"),
                    ("milk_testing", "Fat 4.6%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹1,10,000"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("nddb", "Fodder Seed Kit"),
                    ("bonus", "₹4,100"),
                    ("unlabeled_col_25", "Priority Route"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "N. Arumugam",
                milk: 72.0,
                in_milk: 3,
                dry: 1,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "2 Bags"),
                    ("artificial_insemination", "2 Services"),
                    ("veterinary_door_step_medicines", "Used"),
                    ("bonus", "₹2,050"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "T. Kalaiselvi",
                milk: 52.5,
                in_milk: 2,
                dry: 0,
                sheet: "Melur Subsidy Batch.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fma", "₹12,000"),
                    ("fodder_slip", "Issued"),
                    ("farmers_training", "Attended"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "A. Pitchai",
                milk: 86.0,
                in_milk: 3,
                dry: 2,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "3 Bags"),
                    ("silage", "120 kg"),
                    ("cattle_insurance", "3 Cows"),
                    ("cattle_shed", "Upgraded"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "G. Dhanam",
                milk: 35.8,
                in_milk: 1,
                dry: 1,
                sheet: "Melur Society Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("cattle_feed", "1 Bag"),
                    ("tanii_infertility_treatment", "1 Animal"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
        ],
        "usilampatti" => vec![
            SeedProducer {
                name: "K. Mokkasamy",
                milk: 149.5,
                in_milk: 5,
                dry: 2,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("kcc_loan", "₹95,000"),
                    ("milk_testing", "Fat 4.9%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "5-Cow Unit"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "3 kg"),
                    ("cattle_insurance", "5 Cows"),
                    ("bonus", "₹4,600"),
                    ("best_producers_award", "Union Award"),
                    ("chaff_cutter", "Issued"),
                ],
                remarks: Some("High fat percentage Jersey crossbred herd"),
            },
            SeedProducer {
                name: "S. Ponnuthai",
                milk: 88.0,
                in_milk: 3,
                dry: 1,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹75,000"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "3 Bags"),
                    ("artificial_insemination", "2 Services"),
                    ("anna_insurance", "Active"),
                    ("bonus", "₹2,600"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "M. Veerapandi",
                milk: 112.4,
                in_milk: 4,
                dry: 1,
                sheet: "Usilampatti Vet & Feed.xlsx",
                services: &[
                    ("kcc_loan", "₹60,000"),
                    ("milk_testing", "Daily"),
                    ("fma", "₹14,000"),
                    ("cattle_feed", "4 Bags"),
                    ("silage", "200 kg"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("nddb", "Enrolled"),
                    ("milking_machine", "Subsidy Approved"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "R. Chellammal",
                milk: 59.0,
                in_milk: 2,
                dry: 1,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mineral_mixture", "1 kg"),
                    ("tanii_infertility_treatment", "Treated"),
                    ("farmers_training", "Completed"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "T. Kathiresan",
                milk: 74.2,
                in_milk: 3,
                dry: 0,
                sheet: "Usilampatti Vet & Feed.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "2 Bags"),
                    ("cattle_insurance", "3 Cows"),
                    ("cattle_shed", "Completed"),
                    ("bonus", "₹2,150"),
                    ("unlabeled_col_25", "Check-post booth"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "P. Eswari",
                milk: 41.5,
                in_milk: 2,
                dry: 1,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "1 Bag"),
                    ("anna_insurance", "Active"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "V. Mayandi",
                milk: 126.0,
                in_milk: 5,
                dry: 1,
                sheet: "Usilampatti Vet & Feed.xlsx",
                services: &[
                    ("kcc_loan", "₹80,000"),
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "4 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("artificial_insemination", "3 Services"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("bonus", "₹3,700"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "A. Backiyalakshmi",
                milk: 67.5,
                in_milk: 3,
                dry: 1,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("milch_animal_loan", "₹60,000"),
                    ("cattle_feed", "2 Bags"),
                    ("farmers_training", "Completed"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "N. Sivalingam",
                milk: 96.4,
                in_milk: 4,
                dry: 0,
                sheet: "Usilampatti Vet & Feed.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("fma", "₹16,000"),
                    ("silage", "180 kg"),
                    ("cattle_insurance", "4 Cows"),
                    ("chaff_cutter", "Supplied"),
                    ("bonus", "₹2,900"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "L. Mariyammal",
                milk: 33.0,
                in_milk: 1,
                dry: 1,
                sheet: "Usilampatti Master.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("cattle_feed", "1 Bag"),
                    ("animal_health_camp", "Vaccinated"),
                ],
                remarks: None,
            },
        ],
        "chelampatti" => vec![
            SeedProducer {
                name: "S. Andavar",
                milk: 138.0,
                in_milk: 5,
                dry: 1,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("kcc_loan", "₹85,000"),
                    ("milk_testing", "Fat 4.6%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "Active"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("cattle_insurance", "5 Cows"),
                    ("bonus", "₹4,150"),
                    ("best_producers_award", "Society 1st"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "M. Karthikeyani",
                milk: 79.4,
                in_milk: 3,
                dry: 1,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹65,000"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "3 Bags"),
                    ("artificial_insemination", "2 Services"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "R. Boomiraj",
                milk: 105.2,
                in_milk: 4,
                dry: 1,
                sheet: "Chelampatti Schemes.xlsx",
                services: &[
                    ("kcc_loan", "₹50,000"),
                    ("milk_testing", "Daily"),
                    ("fma", "₹12,500"),
                    ("cattle_feed", "4 Bags"),
                    ("silage", "150 kg"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("chaff_cutter", "Approved"),
                    ("cattle_shed", "Approved"),
                    ("bonus", "₹3,100"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "P. Valli",
                milk: 54.0,
                in_milk: 2,
                dry: 0,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mineral_mixture", "1 kg"),
                    ("tanii_infertility_treatment", "1 Cow"),
                    ("farmers_training", "Completed"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "K. Senthilvel",
                milk: 92.6,
                in_milk: 4,
                dry: 2,
                sheet: "Chelampatti Schemes.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "3 Bags"),
                    ("cattle_insurance", "4 Cows"),
                    ("nddb", "Mineral Demo"),
                    ("milking_machine", "1 Unit"),
                    ("animal_health_camp", "Attended"),
                    ("unlabeled_col_25", "East Hamlet"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "T. Palaniammal",
                milk: 46.8,
                in_milk: 2,
                dry: 1,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "2 Bags"),
                    ("animal_health_camp", "Vaccinated"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "V. Muthuraj",
                milk: 119.5,
                in_milk: 4,
                dry: 1,
                sheet: "Chelampatti Schemes.xlsx",
                services: &[
                    ("kcc_loan", "₹70,000"),
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "4 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("artificial_insemination", "2 Services"),
                    ("bonus", "₹3,500"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "G. Indirani",
                milk: 61.0,
                in_milk: 3,
                dry: 0,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("milch_animal_loan", "₹55,000"),
                    ("cattle_feed", "2 Bags"),
                    ("veterinary_door_step_medicines", "Used"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "N. Dharmar",
                milk: 84.5,
                in_milk: 3,
                dry: 1,
                sheet: "Chelampatti Schemes.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("silage", "100 kg"),
                    ("cattle_insurance", "3 Cows"),
                    ("cattle_shed", "Sanctioned"),
                    ("bonus", "₹2,450"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "A. Kavitha",
                milk: 37.2,
                in_milk: 1,
                dry: 1,
                sheet: "Chelampatti Milk & Services.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("cattle_feed", "1 Bag"),
                    ("farmers_training", "Attended"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
        ],
        // Vadipati tail + additional society dummy records
        _ => vec![
            SeedProducer {
                name: "R. Sundararajan",
                milk: 162.0,
                in_milk: 6,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("kcc_loan", "₹95,000"),
                    ("milk_testing", "Fat 4.7%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mini_dairy", "Active"),
                    ("cattle_feed", "6 Bags"),
                    ("mineral_mixture", "3 kg"),
                    ("cattle_insurance", "6 Cows"),
                    ("bonus", "₹5,100"),
                    ("best_producers_award", "District Merit"),
                    ("milking_machine", "Active"),
                ],
                remarks: Some("Vadipati Bulk Milk Cooler primary producer"),
            },
            SeedProducer {
                name: "K. Revathi",
                milk: 94.5,
                in_milk: 4,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("milch_animal_loan", "₹85,000"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "3 Bags"),
                    ("artificial_insemination", "2 Services"),
                    ("anna_insurance", "Active"),
                    ("bonus", "₹2,850"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "M. Gunasekaran",
                milk: 121.8,
                in_milk: 4,
                dry: 2,
                sheet: "Vadipati Schemes 2026.xlsx",
                services: &[
                    ("kcc_loan", "₹70,000"),
                    ("milk_testing", "Daily"),
                    ("fma", "₹15,000"),
                    ("cattle_feed", "4 Bags"),
                    ("silage", "200 kg"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("chaff_cutter", "Motorized"),
                    ("cattle_shed", "Sanctioned"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "S. Vasuki",
                milk: 58.2,
                in_milk: 2,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("mineral_mixture", "2 kg"),
                    ("tanii_infertility_treatment", "Completed"),
                    ("farmers_training", "Attended"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "P. Thirumalai",
                milk: 81.0,
                in_milk: 3,
                dry: 0,
                sheet: "Vadipati Schemes 2026.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "3 Bags"),
                    ("cattle_insurance", "3 Cows"),
                    ("nddb", "Fodder Kit"),
                    ("bonus", "₹2,300"),
                    ("unlabeled_col_25", "Canal Road Cluster"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "T. Bhuvaneswari",
                milk: 49.5,
                in_milk: 2,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("fodder_slip", "Issued"),
                    ("cattle_feed", "2 Bags"),
                    ("artificial_insemination", "1 Service"),
                    ("animal_health_camp", "Vaccinated"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "V. Sengottaiyan",
                milk: 136.4,
                in_milk: 5,
                dry: 1,
                sheet: "Vadipati Schemes 2026.xlsx",
                services: &[
                    ("kcc_loan", "₹90,000"),
                    ("milk_testing", "Fat 4.6%"),
                    ("spot_acknowledgement", "Enabled"),
                    ("cattle_feed", "5 Bags"),
                    ("mineral_mixture", "2 kg"),
                    ("cattle_insurance", "5 Cows"),
                    ("veterinary_door_step_medicines", "Supplied"),
                    ("bonus", "₹4,000"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "A. Gomathi",
                milk: 69.0,
                in_milk: 3,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("milch_animal_loan", "₹60,000"),
                    ("cattle_feed", "2 Bags"),
                    ("farmers_training", "Completed"),
                    ("anna_insurance", "Active"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "N. Rajkumar",
                milk: 102.0,
                in_milk: 4,
                dry: 0,
                sheet: "Vadipati Schemes 2026.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("spot_acknowledgement", "Enabled"),
                    ("fma", "₹12,000"),
                    ("silage", "150 kg"),
                    ("cattle_shed", "Upgraded"),
                    ("bonus", "₹3,050"),
                ],
                remarks: None,
            },
            SeedProducer {
                name: "G. Maragatham",
                milk: 36.4,
                in_milk: 1,
                dry: 1,
                sheet: "Vadipati Main Register.xlsx",
                services: &[
                    ("milk_testing", "Daily"),
                    ("cattle_feed", "1 Bag"),
                    ("animal_health_camp", "Attended"),
                ],
                remarks: None,
            },
        ],
    }
}

pub async fn run_seed(db: &Db) -> Result<(), AppError> {
    let now = Utc::now();

    // 1. Seed District -> Union -> BMCs -> Villages -> Milk Societies
    let districts_col = db.districts_collection();
    if districts_col
        .find_one(doc! { "code": DEFAULT_DISTRICT_CODE })
        .await?
        .is_none()
    {
        districts_col
            .insert_one(DistrictDoc {
                id: ObjectId::new(),
                code: DEFAULT_DISTRICT_CODE.to_string(),
                name: DEFAULT_DISTRICT_NAME.to_string(),
                tamil_name: DEFAULT_DISTRICT_TAMIL.to_string(),
                created_by: "system".to_string(),
                created_at: now,
                updated_at: now,
            })
            .await?;
    }

    let unions_col = db.unions_collection();
    if unions_col
        .find_one(doc! { "code": DEFAULT_UNION_CODE })
        .await?
        .is_none()
    {
        unions_col
            .insert_one(UnionDoc {
                id: ObjectId::new(),
                code: DEFAULT_UNION_CODE.to_string(),
                name: DEFAULT_UNION_NAME.to_string(),
                district_codes: vec![DEFAULT_DISTRICT_CODE.to_string()],
                created_by: "system".to_string(),
                created_at: now,
                updated_at: now,
            })
            .await?;
    }

    let bmcs_col = db.bmcs_collection();
    for bmc in DEFAULT_BMCS {
        if bmcs_col
            .find_one(doc! { "code": bmc.code })
            .await?
            .is_none()
        {
            bmcs_col
                .insert_one(BmcDoc {
                    id: ObjectId::new(),
                    code: bmc.code.to_string(),
                    name: bmc.name.to_string(),
                    district_code: bmc.district_code.to_string(),
                    union_code: bmc.union_code.to_string(),
                    created_by: "system".to_string(),
                    created_at: now,
                    updated_at: now,
                })
                .await?;
        }
    }

    let villages_col = db.villages_collection();
    for v in VILLAGES {
        if villages_col
            .find_one(doc! { "id": v.id })
            .await?
            .is_none()
        {
            villages_col
                .insert_one(VillageDoc {
                    id_oid: ObjectId::new(),
                    id: v.id.to_string(),
                    name: v.name.to_string(),
                    tamil_name: v.tamil_name.to_string(),
                    society_code: v.society_code.to_string(),
                    district: v.district.to_string(),
                    district_code: v.district_code.to_string(),
                    union_code: v.union_code.to_string(),
                    bmc_code: v.bmc_code.to_string(),
                    default_username: v.default_username.to_string(),
                    created_at: now,
                    updated_at: now,
                })
                .await?;
        }
    }

    let societies_col = db.milk_societies_collection();
    for soc in DEFAULT_MILK_SOCIETIES {
        if societies_col
            .find_one(doc! { "society_id": soc.society_id })
            .await?
            .is_none()
        {
            let v_name = VILLAGES
                .iter()
                .find(|v| v.id == soc.village_id)
                .map(|v| v.name)
                .unwrap_or(soc.village_id);
            societies_col
                .insert_one(MilkSocietyDoc {
                    id: ObjectId::new(),
                    society_id: soc.society_id.to_string(),
                    code: soc.code.to_string(),
                    name: soc.name.to_string(),
                    tamil_name: soc.tamil_name.to_string(),
                    village_id: soc.village_id.to_string(),
                    village_name: v_name.to_string(),
                    bmc_code: soc.bmc_code.to_string(),
                    union_code: DEFAULT_UNION_CODE.to_string(),
                    district_code: DEFAULT_DISTRICT_CODE.to_string(),
                    active: true,
                    created_by: "system".to_string(),
                    created_at: now,
                    updated_at: now,
                })
                .await?;
        }
    }

    // 2. Seed sample dynamic custom schemes if empty
    let schemes_col = db.custom_schemes_collection();
    if schemes_col.count_documents(doc! {}).await? == 0 {
        let initial_schemes = vec![
            CustomSchemeDoc {
                id: ObjectId::new(),
                key: "custom_calf_nutrition".to_string(),
                code: "CS-31".to_string(),
                label: "Special Calf Nutrition Grant".to_string(),
                tamil_label: "சிறப்பு கன்று ஊட்டச்சத்து திட்டம்".to_string(),
                category: "Feed & Fodder".to_string(),
                description: "Supplemental mineral and starter feed kit for crossbred calves".to_string(),
                effective_from: "2026-04-01".to_string(),
                active: true,
                created_by: "admin".to_string(),
                created_at: now,
                updated_at: now,
            },
            CustomSchemeDoc {
                id: ObjectId::new(),
                key: "custom_solar_chaff".to_string(),
                code: "CS-32".to_string(),
                label: "Solar Chaff & Shed Support".to_string(),
                tamil_label: "சூரிய ஒளி தீவன வெட்டி உதவி".to_string(),
                category: "Infrastructure & Equipment".to_string(),
                description: "Subsidized solar-assisted dairy shed lighting and chaff equipment".to_string(),
                effective_from: "2026-06-01".to_string(),
                active: true,
                created_by: "admin".to_string(),
                created_at: now,
                updated_at: now,
            },
        ];
        schemes_col.insert_many(initial_schemes).await?;
    }

    // 3. Seed Admin account + 5 Village accounts
    let users = db.users_collection();
    if users.find_one(doc! { "username": "admin" }).await?.is_none() {
        let admin_pass = std::env::var("ADMIN_DEFAULT_PASSWORD")
            .ok()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "Aavin@Admin2026".to_string());
        let password_hash = hash_password(&admin_pass)?;
        users
            .insert_one(VillageUserDoc {
                id: ObjectId::new(),
                username: "admin".to_string(),
                password_hash,
                role: "admin".to_string(),
                village_id: "all".to_string(),
                village_name: "Madurai Union (All Villages)".to_string(),
                village_name_tamil: "மதுரை பால் உற்பத்தியாளர் ஒன்றியம்".to_string(),
                society_code: DEFAULT_UNION_CODE.to_string(),
                society_id: None,
                society_name: None,
                district_code: Some(DEFAULT_DISTRICT_CODE.to_string()),
                union_code: Some(DEFAULT_UNION_CODE.to_string()),
                active: true,
                token_version: 0,
                created_at: now,
                updated_at: now,
            })
            .await?;
        tracing::info!("Seeded union administrator account (username: admin)");
    }

    for village in VILLAGES {
        let existing = users
            .find_one(doc! { "username": village.default_username })
            .await?;

        if existing.is_none() {
            let password_hash = hash_password(village.default_password)?;
            let doc = VillageUserDoc {
                id: ObjectId::new(),
                username: village.default_username.to_string(),
                password_hash,
                role: "village_user".to_string(),
                village_id: village.id.to_string(),
                village_name: village.name.to_string(),
                village_name_tamil: village.tamil_name.to_string(),
                society_code: village.society_code.to_string(),
                society_id: None,
                society_name: None,
                district_code: Some(village.district_code.to_string()),
                union_code: Some(village.union_code.to_string()),
                active: true,
                token_version: 0,
                created_at: now,
                updated_at: now,
            };
            users.insert_one(doc).await?;
            tracing::info!(
                village = village.name,
                username = village.default_username,
                "Seeded village login account"
            );
        }

        let village_socs: Vec<&crate::schema::DefaultMilkSocietyDef> = DEFAULT_MILK_SOCIETIES
            .iter()
            .filter(|s| s.village_id == village.id)
            .collect();

        let records_col = db.records_collection(village.id);
        let count = records_col.count_documents(doc! {}).await?;
        if count == 0 {
            let prefix = village_prefix(village.id);
            let sample = village_producers(village.id);
            let docs: Vec<MemberRecordDoc> = sample
                .into_iter()
                .enumerate()
                .map(|(idx, p)| {
                    let soc = village_socs[idx % village_socs.len()];
                    let mut svc_map = BTreeMap::new();
                    for (k, detail) in p.services {
                        svc_map.insert(
                            (*k).to_string(),
                            ServiceEntry {
                                received: true,
                                detail: Some((*detail).to_string()),
                            },
                        );
                    }
                    if idx % 3 == 0 {
                        svc_map.insert(
                            "custom_calf_nutrition".to_string(),
                            ServiceEntry {
                                received: true,
                                detail: Some("Calf Kit Issued".to_string()),
                            },
                        );
                    }
                    let sl = (idx + 1) as i64;
                    let ts = now - Duration::days((15 - idx) as i64);
                    let services = normalize_services_sparse(Some(svc_map));
                    let mut doc = MemberRecordDoc {
                        id: ObjectId::new(),
                        village_id: village.id.to_string(),
                        society_id: soc.society_id.to_string(),
                        society_name: soc.name.to_string(),
                        society_code: soc.code.to_string(),
                        sl_no: sl,
                        member_number: format!("{prefix}-{:04}", 1001 + idx),
                        member_name: p.name.to_string(),
                        milk_quantity_liters: p.milk,
                        milch_animals_in_milk: p.in_milk,
                        milch_animals_dry: p.dry,
                        services_count: 0,
                        received_services: Vec::new(),
                        search_tokens: Vec::new(),
                        services,
                        source_sheet: p.sheet.to_string(),
                        remarks: p.remarks.map(str::to_string),
                        created_by: village.default_username.to_string(),
                        created_at: ts,
                        updated_at: ts,
                    };
                    doc.refresh_materialized_fields();
                    doc
                })
                .collect();

            let inserted_len = docs.len();
            records_col.insert_many(docs).await?;
            tracing::info!(
                village = village.name,
                count = inserted_len,
                "Seeded initial village member records across milk societies"
            );
        } else {
            // Backfill legacy records missing society_id across the village's societies
            use futures_util::TryStreamExt;
            let mut cursor = records_col
                .find(doc! { "$or": [{ "society_id": { "$exists": false } }, { "society_id": "" }] })
                .await?;
            let mut idx = 0_usize;
            while let Some(mut existing_doc) = cursor.try_next().await? {
                let soc = village_socs[idx % village_socs.len()];
                existing_doc.society_id = soc.society_id.to_string();
                existing_doc.society_name = soc.name.to_string();
                existing_doc.society_code = soc.code.to_string();
                existing_doc.refresh_materialized_fields();
                records_col
                    .update_one(
                        doc! { "_id": existing_doc.id },
                        doc! {
                            "$set": {
                                "society_id": &existing_doc.society_id,
                                "society_name": &existing_doc.society_name,
                                "society_code": &existing_doc.society_code,
                                "services_count": existing_doc.services_count,
                                "received_services": &existing_doc.received_services,
                                "search_tokens": &existing_doc.search_tokens,
                            }
                        },
                    )
                    .await?;
                idx += 1;
            }
        }
    }

    Ok(())
}
