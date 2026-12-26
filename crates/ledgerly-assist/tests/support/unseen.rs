//! Six bills in designs drawn after the reader was finished (commit 1f3a4030), and measured once.
//!
//! provenance: derived. The bills are `fixtures/pdf/unseen-*.html`, invented, printed by a browser
//! (Chromium, 2026-12-26); each value is copied by hand from the HTML, before the first reading.
//! A name is the whole description cell. A rate of tax printed in two halves is no whole rate.

use super::bills::Want;

pub(crate) struct Unseen {
    pub(crate) name: &'static str,
    pub(crate) pdf: &'static [u8],
    pub(crate) want: Want,
}

/// The designs, with what a person reads on each.
#[allow(clippy::too_many_lines, reason = "one table of cases")]
pub(crate) fn unseen() -> Vec<Unseen> {
    vec![
        // 50 x 60 less 10% = 2,700; 25 x 32 = 800; 6% of 3,500 = 210 a head.
        Unseen {
            name: "pharmacy wholesaler",
            pdf: include_bytes!("../fixtures/pdf/unseen-pharmacy.pdf"),
            want: Want {
                number: "NPD26-04418",
                date: "2026-05-18",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "NETRAVATI PHARMA DISTRIBUTORS",
                taxable: "3500.00",
                cgst: "210.00",
                sgst: "210.00",
                round_off: "0.00",
                total: "3920.00",
                items: &[
                    [
                        "COUGH SYRUP 100ML",
                        "3004",
                        "50",
                        "",
                        "60",
                        "10%",
                        "",
                        "2700.00",
                    ],
                    ["PAIN BALM 30G", "3004", "25", "", "32", "0%", "", "800.00"],
                ],
                ..Want::default()
            },
        },
        // 24,700 at 6% is 1,482 a head. The rows are trips and describe no goods.
        Unseen {
            name: "transporter",
            pdf: include_bytes!("../fixtures/pdf/unseen-transport.pdf"),
            want: Want {
                number: "1093",
                date: "2026-08-27",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Zuari Goods Carriers",
                taxable: "24700.00",
                cgst: "1482.00",
                sgst: "1482.00",
                total: "27664.00",
                ..Want::default()
            },
        },
        // 200 x 92 - 400 = 18,000; 120.5 x 88 = 10,604; 18% of 29,000 (with packing) = 5,220.
        Unseen {
            name: "manufacturer's grid",
            pdf: include_bytes!("../fixtures/pdf/unseen-manufacturer.pdf"),
            want: Want {
                number: "ICPL/0267/26-27",
                date: "2026-07-09",
                gstin: "27ZZZZZ1111Z1ZK",
                name: "Indrayani Castings Private Limited",
                place: "29-Karnataka",
                taxable: "28604.00",
                igst: "5220.00",
                total: "34220.00",
                items: &[
                    [
                        "CI Weight Block 20 kg Part: WB-20",
                        "7325",
                        "200",
                        "Kgs",
                        "92",
                        "Rs 400.00",
                        "",
                        "18000.00",
                    ],
                    [
                        "CI Base Plate Part: BP-04",
                        "7325",
                        "120.5",
                        "Kgs",
                        "88",
                        "Rs 0.00",
                        "",
                        "10604.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 4 x 220 + 4 x 60 = 1,120; 2.5% is 28 a head.
        Unseen {
            name: "thermal receipt",
            pdf: include_bytes!("../fixtures/pdf/unseen-receipt.pdf"),
            want: Want {
                number: "7741",
                date: "2026-10-03",
                gstin: "24ZZZZZ1111Z1ZQ",
                name: "HOTEL TAPTI RESIDENCY",
                taxable: "1120.00",
                cgst: "28.00",
                sgst: "28.00",
                total: "1176.00",
                items: &[
                    ["Veg Thali", "", "4", "", "220", "", "", "880.00"],
                    ["Lime Soda", "", "4", "", "60", "", "", "240.00"],
                ],
                ..Want::default()
            },
        },
        // 1,800 + 2 x 300 = 2,400; 18% is 432.
        Unseen {
            name: "hosting invoice",
            pdf: include_bytes!("../fixtures/pdf/unseen-hosting.pdf"),
            want: Want {
                number: "CC-2026-000871",
                date: "2026-11-01",
                gstin: "21ZZZZZ1111Z1ZW",
                name: "Chilika Cloud Services LLP",
                taxable: "2400.00",
                igst: "432.00",
                total: "2832.00",
                items: &[
                    [
                        "Web hosting, business plan 1 Nov 2026 \u{2013} 31 Oct 2027",
                        "",
                        "1",
                        "",
                        "1800",
                        "",
                        "18",
                        "1800.00",
                    ],
                    ["Domain renewal", "", "2", "", "300", "", "18", "600.00"],
                ],
                ..Want::default()
            },
        },
        // Rupees and paise in columns of their own. 9,375 + 6,205 = 15,580; 18% is 2,804.40.
        Unseen {
            name: "rupees and paise apart",
            pdf: include_bytes!("../fixtures/pdf/unseen-shop.pdf"),
            want: Want {
                number: "2216",
                date: "2026-12-12",
                gstin: "32ZZZZZ1111Z1ZT",
                name: "Pamba Steel & Cement",
                taxable: "15580.00",
                igst: "2804.40",
                round_off: "-0.40",
                total: "18384.00",
                items: &[
                    [
                        "TMT bar 12 mm",
                        "7214",
                        "150",
                        "kg",
                        "62.5",
                        "",
                        "",
                        "9375.00",
                    ],
                    [
                        "Cement bag 50 kg",
                        "2523",
                        "20",
                        "bag",
                        "310.25",
                        "",
                        "",
                        "6205.00",
                    ],
                ],
                ..Want::default()
            },
        },
    ]
}

/// Five more, drawn after what the six showed was mended, and measured once (`again-*.html`). They
/// hold traps on purpose: a market cess that is no GST cess, a price for 1,000 copies, a price with
/// tax in it, a letter with no table.
#[allow(clippy::too_many_lines, reason = "one table of cases")]
pub(crate) fn again() -> Vec<Unseen> {
    vec![
        // 600 x 74.50 = 44,700; 250 x 88 = 22,000; 66,700 less 2% = 65,366; 5% is 3,268.30.
        Unseen {
            name: "textile wholesaler",
            pdf: include_bytes!("../fixtures/pdf/again-textile.pdf"),
            want: Want {
                number: "NF/1182",
                date: "2026-06-07",
                gstin: "33ZZZZZ1111Z1ZR",
                name: "NOYYAL FABRICS",
                taxable: "65366.00",
                igst: "3268.30",
                round_off: "-0.30",
                total: "68634.00",
                items: &[
                    [
                        "POPLIN WHITE 44\"",
                        "5208",
                        "600",
                        "Mtrs",
                        "74.5",
                        "",
                        "",
                        "44700.00",
                    ],
                    [
                        "CAMBRIC DYED",
                        "5208",
                        "250",
                        "Mtrs",
                        "88",
                        "",
                        "",
                        "22000.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 40,000 at 18% is 7,200. There is no table.
        Unseen {
            name: "letter",
            pdf: include_bytes!("../fixtures/pdf/again-letter.pdf"),
            want: Want {
                number: "MDS-31",
                date: "2026-08-14",
                gstin: "30ZZZZZ1111Z1ZX",
                name: "Mandovi Design Studio",
                taxable: "40000.00",
                igst: "7200.00",
                total: "47200.00",
                ..Want::default()
            },
        },
        // 10 x 14,500 = 145,000; with commission, labour and market cess 149,950; 5% is 7,497.50.
        Unseen {
            name: "commission agent",
            pdf: include_bytes!("../fixtures/pdf/again-mandi.pdf"),
            want: Want {
                number: "556",
                date: "2027-01-21",
                gstin: "27ZZZZZ1111Z1ZK",
                name: "Bhima Trading Company",
                taxable: "149950.00",
                igst: "7497.50",
                round_off: "0.50",
                total: "157448.00",
                items: &[[
                    "Red Chilli Dry",
                    "0904",
                    "10",
                    "Qtl",
                    "14500",
                    "",
                    "",
                    "145000.00",
                ]],
                ..Want::default()
            },
        },
        // 4,720 + 590 = 5,310 with tax; 4,500 before it; 810 is 18%. No price or amount before tax is
        // printed in a row.
        Unseen {
            name: "retail, prices with tax",
            pdf: include_bytes!("../fixtures/pdf/again-retail.pdf"),
            want: Want {
                number: "HEM/R/00912",
                date: "2026-09-30",
                gstin: "19ZZZZZ1111Z1ZH",
                name: "Hooghly Electronics Mart",
                place: "29-Karnataka",
                taxable: "4500.00",
                igst: "810.00",
                tax: "810.00",
                total: "5310.00",
                items: &[
                    ["Table fan 400 mm (8414)", "8414", "2", "", "", "", "18", ""],
                    ["LED strip 5 m (9405)", "9405", "1", "", "", "", "18", ""],
                ],
                ..Want::default()
            },
        },
        // 2,000 at 9,000 a thousand = 18,000; 5,000 at 640 = 3,200; 18% of 21,200 is 3,816. The rate is
        // for 1,000, so no rate for one is printed.
        Unseen {
            name: "printing press",
            pdf: include_bytes!("../fixtures/pdf/again-press.pdf"),
            want: Want {
                number: "SOP-2026/310",
                date: "2026-11-16",
                gstin: "10ZZZZZ1111Z1ZZ",
                name: "Sone Offset Printers",
                taxable: "21200.00",
                igst: "3816.00",
                total: "25016.00",
                items: &[
                    [
                        "Bill books, duplicate, 50 leaves",
                        "4820",
                        "2000",
                        "",
                        "",
                        "",
                        "",
                        "18000.00",
                    ],
                    [
                        "Handbills A5 single colour",
                        "4911",
                        "5000",
                        "",
                        "",
                        "",
                        "",
                        "3200.00",
                    ],
                ],
                ..Want::default()
            },
        },
    ]
}

/// Six more, drawn on 2026-12-26 after the reader of commit cff5fbd32 was finished, by other tools:
/// `fixtures/pdf/third.py` (`ReportLab` 5.1.3) and `LibreOffice`. The values were copied by hand from
/// the script before the first reading, and the reader was not changed after it.
#[allow(clippy::too_many_lines, reason = "one table of cases")]
pub(crate) fn third() -> Vec<Unseen> {
    vec![
        // 120 x 540 = 64,800; 80 x 310 = 24,800; with 1,200 for loading 90,800; 18% is 16,344.
        Unseen {
            name: "tile dealer",
            pdf: include_bytes!("../fixtures/pdf/third-tiles.pdf"),
            want: Want {
                number: "TH/26-27/0394",
                date: "2026-10-11",
                gstin: "08ZZZZZ1111Z1ZK",
                name: "ARAVALLI TILE HOUSE",
                place: "Karnataka",
                taxable: "90800.00",
                igst: "16344.00",
                total: "107144.00",
                items: &[
                    [
                        "Vitrified tile 600 x 600, ivory",
                        "6907",
                        "120",
                        "Boxes",
                        "540",
                        "",
                        "",
                        "64800.00",
                    ],
                    [
                        "Wall tile 300 x 450, blue",
                        "6907",
                        "80",
                        "Boxes",
                        "310",
                        "",
                        "",
                        "24800.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 20 x 245 = 4,900 at 6% a head 294; 10 x 180 less 5% = 1,710 at 9% a head 153.90; 7,505.80 rounded.
        Unseen {
            name: "office supplies",
            pdf: include_bytes!("../fixtures/pdf/third-office.pdf"),
            want: Want {
                number: "NOM/5521",
                date: "2026-09-23",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Netravati Office Mart",
                taxable: "6610.00",
                cgst: "447.90",
                sgst: "447.90",
                round_off: "0.20",
                total: "7506.00",
                items: &[
                    [
                        "Copier paper A4 75 GSM",
                        "4802",
                        "20",
                        "Ream",
                        "245",
                        "0%",
                        "",
                        "4900.00",
                    ],
                    [
                        "Stapler, heavy duty",
                        "8472",
                        "10",
                        "Nos",
                        "180",
                        "5%",
                        "",
                        "1710.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 18,000 + 1,500 = 19,500; 18% is 3,510.
        Unseen {
            name: "lift maintenance",
            pdf: include_bytes!("../fixtures/pdf/third-lift.pdf"),
            want: Want {
                number: "LC-2026-1187",
                date: "2026-11-28",
                gstin: "36ZZZZZ1111Z1ZL",
                name: "Musi Lift Care Private Limited",
                taxable: "19500.00",
                igst: "3510.00",
                total: "23010.00",
                items: &[
                    [
                        "Lift maintenance, October to December 2026",
                        "998718",
                        "",
                        "",
                        "",
                        "",
                        "",
                        "18000.00",
                    ],
                    [
                        "Emergency visit, 14 November",
                        "998718",
                        "",
                        "",
                        "",
                        "",
                        "",
                        "1500.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 48 x 112.50 = 5,400 at 5%; 144 x 21.25 = 3,060 at 18%; 135 + 275.40 a head; 9,280.80 rounded.
        Unseen {
            name: "grocery distributor, fixed letters",
            pdf: include_bytes!("../fixtures/pdf/third-grocery.pdf"),
            want: Want {
                number: "KN8820",
                date: "2026-12-09",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "KALI NADI AGENCIES",
                taxable: "8460.00",
                cgst: "410.40",
                sgst: "410.40",
                round_off: "0.20",
                total: "9281.00",
                items: &[
                    [
                        "TOOR DAL 1KG",
                        "0713",
                        "48",
                        "",
                        "112.5",
                        "",
                        "5",
                        "5400.00",
                    ],
                    [
                        "BATH SOAP 100G",
                        "3401",
                        "144",
                        "",
                        "21.25",
                        "",
                        "18",
                        "3060.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 3 x 2,150 = 6,450; 980; 18% of 7,430 is 1,337.40.
        Unseen {
            name: "printer supplies",
            pdf: include_bytes!("../fixtures/pdf/third-toner.pdf"),
            want: Want {
                number: "R-552",
                date: "2026-11-19",
                gstin: "07ZZZZZ1111Z1ZM",
                name: "Yamuna Print Supplies",
                taxable: "7430.00",
                igst: "1337.40",
                total: "8767.40",
                items: &[
                    [
                        "Toner cartridge, black",
                        "8443",
                        "3",
                        "pcs",
                        "2150",
                        "",
                        "",
                        "6450.00",
                    ],
                    [
                        "Paper tray, 250 sheets",
                        "8443",
                        "1",
                        "pc",
                        "980",
                        "",
                        "",
                        "980.00",
                    ],
                ],
                ..Want::default()
            },
        },
        // 1,250.5 x 46 = 57,523; 500 x 38.50 = 19,250; 18% of 76,773 is 13,819.14; 90,592.14 rounded.
        Unseen {
            name: "chemicals (LibreOffice)",
            pdf: include_bytes!("../fixtures/pdf/third-chemical.pdf"),
            want: Want {
                number: "MCI/G/2093",
                date: "2026-11-02",
                gstin: "24ZZZZZ1111Z1ZQ",
                name: "Mahi Chem Industries LLP",
                taxable: "76773.00",
                igst: "13819.14",
                round_off: "-0.14",
                total: "90592.00",
                items: &[
                    [
                        "Caustic soda flakes",
                        "2815",
                        "1250.5",
                        "Kg",
                        "46",
                        "",
                        "",
                        "57523.00",
                    ],
                    [
                        "Soda ash, light",
                        "2836",
                        "500",
                        "Kg",
                        "38.5",
                        "",
                        "",
                        "19250.00",
                    ],
                ],
                ..Want::default()
            },
        },
    ]
}
