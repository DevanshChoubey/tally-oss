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
