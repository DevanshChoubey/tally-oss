//! The measured set: invented bills, each with what is printed on it (`drawn`) and, written out
//! by hand beside it, what a person reads from it (`want`).
//!
//! provenance: derived. The arithmetic of each bill is in the note above it. Every company, name
//! and number is invented; the GSTINs are `ZZZZZ` patterns whose check characters were worked out
//! with the mod-36 rule, apart from the reader. The buyer is always Meena Stores,
//! `29ZZZZZ2222Z1ZA`, the company the bill is read for.
//!
//! An empty value in `want` means that the bill does not print it. Reading one there is wrong.

/// An item row: description (`|` where it wraps), HSN or SAC, quantity, unit, rate, discount, GST
/// rate, amount.
pub(crate) type Row = [&'static str; 8];

/// What is printed on a bill, as printed.
#[derive(Debug, Default)]
pub(crate) struct Drawn {
    pub(crate) title: &'static str,
    pub(crate) name: &'static str,
    pub(crate) address: &'static str,
    pub(crate) gstin: &'static str,
    pub(crate) number: &'static str,
    pub(crate) date: &'static str,
    pub(crate) place: &'static str,
    pub(crate) items: &'static [Row],
    /// The lines of the totals: label and figure.
    pub(crate) totals: &'static [(&'static str, &'static str)],
    /// The rows of the tax summary, its total row last when it has one.
    pub(crate) summary: &'static [[&'static str; 7]],
}

/// What a person reads: figures plain, dates year first.
#[derive(Debug, Default)]
pub(crate) struct Want {
    pub(crate) number: &'static str,
    pub(crate) date: &'static str,
    pub(crate) gstin: &'static str,
    pub(crate) name: &'static str,
    pub(crate) place: &'static str,
    pub(crate) taxable: &'static str,
    pub(crate) cgst: &'static str,
    pub(crate) sgst: &'static str,
    pub(crate) igst: &'static str,
    pub(crate) cess: &'static str,
    pub(crate) tax: &'static str,
    pub(crate) round_off: &'static str,
    pub(crate) total: &'static str,
    pub(crate) items: &'static [Row],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Layout {
    LabelsLeft,
    AmountsRight,
    TwoColumnHead,
    SeveralRates,
    InterState,
    BillOfSupply,
    Service,
    DiscountRoundOff,
    HindiEnglish,
    MultiPage,
}

impl Layout {
    pub(crate) const ALL: [(Layout, &'static str); 10] = [
        (Layout::LabelsLeft, "labels left"),
        (Layout::AmountsRight, "amounts right"),
        (Layout::TwoColumnHead, "two-column head"),
        (Layout::SeveralRates, "several rates"),
        (Layout::InterState, "inter-State"),
        (Layout::BillOfSupply, "bill of supply"),
        (Layout::Service, "service, SAC"),
        (Layout::DiscountRoundOff, "discount, round-off"),
        (Layout::HindiEnglish, "Hindi and English"),
        (Layout::MultiPage, "multi-page"),
    ];
}

pub(crate) struct Bill {
    pub(crate) layout: Layout,
    pub(crate) drawn: Drawn,
    pub(crate) want: Want,
}

/// The company the bills are read for.
pub(crate) const OWN: &str = "29ZZZZZ2222Z1ZA";

const TAX_INVOICE: &str = "TAX INVOICE";

/// All the bills.
pub(crate) fn all() -> Vec<Bill> {
    let mut bills = simple();
    bills.extend(tables());
    bills.extend(kinds());
    bills.extend(rest());
    bills
}

fn bill(layout: Layout, drawn: Drawn, want: Want) -> Bill {
    Bill {
        layout,
        drawn,
        want,
    }
}

#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn simple() -> Vec<Bill> {
    vec![
        // 15,000.00 at 9% is 1,350.00 for each head; 15,000 + 2,700 = 17,700.
        bill(
            Layout::LabelsLeft,
            Drawn {
                title: TAX_INVOICE,
                name: "Kaveri Stationers",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "KS/2026/0042",
                date: "15/03/2026",
                place: "Karnataka (29)",
                totals: &[
                    ("Taxable Value", "15,000.00"),
                    ("CGST @ 9%", "1,350.00"),
                    ("SGST @ 9%", "1,350.00"),
                    ("Total Tax", "2,700.00"),
                    ("Total", "17,700.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "KS/2026/0042",
                date: "2026-03-15",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Kaveri Stationers",
                place: "Karnataka (29)",
                taxable: "15000.00",
                cgst: "1350.00",
                sgst: "1350.00",
                tax: "2700.00",
                total: "17700.00",
                ..Want::default()
            },
        ),
        // 2,500.00 at 2.5% is 62.50 for each head; 2,500 + 125 = 2,625.
        bill(
            Layout::LabelsLeft,
            Drawn {
                title: "GST INVOICE",
                name: "Malnad Paper Mart",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "MPM-118",
                date: "02-04-2026",
                totals: &[
                    ("Taxable Amount", "Rs. 2,500.00"),
                    ("CGST 2.5%", "Rs. 62.50"),
                    ("SGST 2.5%", "Rs. 62.50"),
                    ("Invoice Total", "Rs. 2,625.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "MPM-118",
                date: "2026-04-02",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Malnad Paper Mart",
                taxable: "2500.00",
                cgst: "62.50",
                sgst: "62.50",
                total: "2625.00",
                ..Want::default()
            },
        ),
        // A two-digit year. 12,500.00 at 12% is 1,500.00; the total is 14,000.00.
        bill(
            Layout::LabelsLeft,
            Drawn {
                title: TAX_INVOICE,
                name: "Nilgiri Tea House",
                gstin: "33ZZZZZ1111Z1ZR",
                number: "7",
                date: "21/04/26",
                place: "Karnataka",
                totals: &[
                    ("Taxable Value", "12,500.00"),
                    ("IGST @ 12%", "1,500.00"),
                    ("Grand Total", "14,000.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "7",
                date: "2026-04-21",
                gstin: "33ZZZZZ1111Z1ZR",
                name: "Nilgiri Tea House",
                place: "Karnataka",
                taxable: "12500.00",
                igst: "1500.00",
                total: "14000.00",
                ..Want::default()
            },
        ),
        // 84,200.00 at 18% is 15,156.00; together 99,356.00.
        bill(
            Layout::AmountsRight,
            Drawn {
                title: TAX_INVOICE,
                name: "Godavari Hardware",
                address: "7-1-44, Mill Road, Warangal 506002",
                gstin: "36ZZZZZ1111Z1ZL",
                number: "GH/331",
                date: "09-05-2026",
                place: "29-Karnataka",
                totals: &[
                    ("Taxable Value", "84,200.00"),
                    ("IGST @ 18%", "15,156.00"),
                    ("Grand Total", "99,356.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "GH/331",
                date: "2026-05-09",
                gstin: "36ZZZZZ1111Z1ZL",
                name: "Godavari Hardware",
                place: "29-Karnataka",
                taxable: "84200.00",
                igst: "15156.00",
                total: "99356.00",
                ..Want::default()
            },
        ),
        // 6,400.00 at 9% is 576.00 for each head; the tax is 1,152.00 and the total 7,552.00.
        bill(
            Layout::AmountsRight,
            Drawn {
                title: TAX_INVOICE,
                name: "Chamundi Electricals",
                address: "Shop 4, Temple Road, Mysuru 570001",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "CE-2026-77",
                date: "11 May 2026",
                totals: &[
                    ("Taxable Value", "6,400.00"),
                    ("CGST @ 9%", "576.00"),
                    ("SGST @ 9%", "576.00"),
                    ("Total Tax", "1,152.00"),
                    ("Total", "7,552.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "CE-2026-77",
                date: "2026-05-11",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Chamundi Electricals",
                taxable: "6400.00",
                cgst: "576.00",
                sgst: "576.00",
                tax: "1152.00",
                total: "7552.00",
                ..Want::default()
            },
        ),
        // 1,333.00 at 5% is 66.65; 1,399.65 is rounded up by 0.35, and no sign is printed.
        bill(
            Layout::AmountsRight,
            Drawn {
                title: TAX_INVOICE,
                name: "Sahyadri Foods",
                address: "Plot 12, Station Road, Satara 415001",
                gstin: "27ZZZZZ1111Z1ZK",
                number: "SF/9",
                date: "30.06.2026",
                place: "Karnataka",
                totals: &[
                    ("Taxable Value", "1,333.00"),
                    ("IGST @ 5%", "66.65"),
                    ("Round Off", "0.35"),
                    ("Total Amount", "1,400.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "SF/9",
                date: "2026-06-30",
                gstin: "27ZZZZZ1111Z1ZK",
                name: "Sahyadri Foods",
                place: "Karnataka",
                taxable: "1333.00",
                igst: "66.65",
                round_off: "0.35",
                total: "1400.00",
                ..Want::default()
            },
        ),
    ]
}

#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn tables() -> Vec<Bill> {
    vec![
        // 100 x 40.00 less 5% = 3,800.00; 10 x 30.00 = 300.00; 6% of 4,100 = 246.00 a head.
        bill(
            Layout::TwoColumnHead,
            Drawn {
                title: TAX_INVOICE,
                name: "Kaveri Stationers",
                address: "12, Lake Road, Mysuru 570001",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "KS/42",
                date: "15-Mar-2026",
                place: "Karnataka",
                items: &[
                    [
                        "Notebook A5 ruled",
                        "4820",
                        "100",
                        "Nos",
                        "40.00",
                        "5%",
                        "12%",
                        "3,800.00",
                    ],
                    [
                        "Pencil Box",
                        "4202",
                        "10",
                        "Nos",
                        "30.00",
                        "",
                        "12%",
                        "300.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "4,100.00"),
                    ("CGST @ 6%", "246.00"),
                    ("SGST @ 6%", "246.00"),
                    ("Grand Total", "4,592.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "KS/42",
                date: "2026-03-15",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Kaveri Stationers",
                place: "Karnataka",
                taxable: "4100.00",
                cgst: "246.00",
                sgst: "246.00",
                total: "4592.00",
                items: &[
                    [
                        "Notebook A5 ruled",
                        "4820",
                        "100",
                        "Nos",
                        "40",
                        "5%",
                        "12",
                        "3800.00",
                    ],
                    ["Pencil Box", "4202", "10", "Nos", "30", "", "12", "300.00"],
                ],
                ..Want::default()
            },
        ),
        // 2 x 2,500.00 = 5,000.00; 18% is 900.00.
        bill(
            Layout::TwoColumnHead,
            Drawn {
                title: TAX_INVOICE,
                name: "Vindhya Furniture",
                address: "Survey 88, Ring Road, Rajkot 360001",
                gstin: "24ZZZZZ1111Z1ZQ",
                number: "VF-0093",
                date: "20-Jul-2026",
                place: "Karnataka",
                items: &[[
                    "Office chair with|arm rest, black",
                    "9401",
                    "2",
                    "Nos",
                    "2,500.00",
                    "",
                    "18%",
                    "5,000.00",
                ]],
                totals: &[
                    ("Taxable Value", "5,000.00"),
                    ("IGST @ 18%", "900.00"),
                    ("Grand Total", "5,900.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "VF-0093",
                date: "2026-07-20",
                gstin: "24ZZZZZ1111Z1ZQ",
                name: "Vindhya Furniture",
                place: "Karnataka",
                taxable: "5000.00",
                igst: "900.00",
                total: "5900.00",
                items: &[[
                    "Office chair with arm rest, black",
                    "9401",
                    "2",
                    "Nos",
                    "2500",
                    "",
                    "18",
                    "5000.00",
                ]],
                ..Want::default()
            },
        ),
        // 5 x 1,120.00 = 5,600.00; 12 x 85.50 = 1,026.00; 2.5 x 640.00 = 1,600.00; together
        // 8,226.00; 18% is 1,480.68; the total 9,706.68.
        bill(
            Layout::TwoColumnHead,
            Drawn {
                title: TAX_INVOICE,
                name: "Deccan Tools",
                address: "Unit 3, Canal Road, Nizamabad 503001",
                gstin: "36ZZZZZ1111Z1ZL",
                number: "DT/26-27/0815",
                date: "01-Aug-2026",
                place: "Karnataka",
                items: &[
                    [
                        "Drill bit set 13 pcs",
                        "8207",
                        "5",
                        "Set",
                        "1,120.00",
                        "",
                        "18%",
                        "5,600.00",
                    ],
                    [
                        "Hacksaw blade 300 mm",
                        "8202",
                        "12",
                        "Pcs",
                        "85.50",
                        "",
                        "18%",
                        "1,026.00",
                    ],
                    [
                        "Copper wire",
                        "7408",
                        "2.500",
                        "Kg",
                        "640.00",
                        "",
                        "18%",
                        "1,600.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "8,226.00"),
                    ("IGST @ 18%", "1,480.68"),
                    ("Grand Total", "9,706.68"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "DT/26-27/0815",
                date: "2026-08-01",
                gstin: "36ZZZZZ1111Z1ZL",
                name: "Deccan Tools",
                place: "Karnataka",
                taxable: "8226.00",
                igst: "1480.68",
                total: "9706.68",
                items: &[
                    [
                        "Drill bit set 13 pcs",
                        "8207",
                        "5",
                        "Set",
                        "1120",
                        "",
                        "18",
                        "5600.00",
                    ],
                    [
                        "Hacksaw blade 300 mm",
                        "8202",
                        "12",
                        "Pcs",
                        "85.5",
                        "",
                        "18",
                        "1026.00",
                    ],
                    [
                        "Copper wire",
                        "7408",
                        "2.5",
                        "Kg",
                        "640",
                        "",
                        "18",
                        "1600.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // 50 x 120 = 6,000 at 5% (150 a head); 20 x 150 = 3,000 at 12% (180); 10 x 200 = 2,000 at
        // 18% (180): 11,000 taxable, 510 a head, 1,020 tax, 12,020 in all.
        bill(
            Layout::SeveralRates,
            Drawn {
                title: TAX_INVOICE,
                name: "Annapurna Provisions",
                address: "9, Market Street, Hassan 573201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "AP/1204",
                date: "03/09/2026",
                place: "Karnataka",
                items: &[
                    [
                        "Toor dal", "0713", "50", "Kg", "120.00", "", "5%", "6,000.00",
                    ],
                    [
                        "Steel ladle",
                        "8215",
                        "20",
                        "Nos",
                        "150.00",
                        "",
                        "12%",
                        "3,000.00",
                    ],
                    [
                        "Floor cleaner",
                        "3402",
                        "10",
                        "Nos",
                        "200.00",
                        "",
                        "18%",
                        "2,000.00",
                    ],
                ],
                totals: &[("Grand Total", "12,020.00")],
                summary: &[
                    [
                        "0713", "6,000.00", "2.5%", "150.00", "2.5%", "150.00", "300.00",
                    ],
                    ["8215", "3,000.00", "6%", "180.00", "6%", "180.00", "360.00"],
                    ["3402", "2,000.00", "9%", "180.00", "9%", "180.00", "360.00"],
                    ["Total", "11,000.00", "", "510.00", "", "510.00", "1,020.00"],
                ],
            },
            Want {
                number: "AP/1204",
                date: "2026-09-03",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Annapurna Provisions",
                place: "Karnataka",
                taxable: "11000.00",
                cgst: "510.00",
                sgst: "510.00",
                tax: "1020.00",
                total: "12020.00",
                items: &[
                    ["Toor dal", "0713", "50", "Kg", "120", "", "5", "6000.00"],
                    [
                        "Steel ladle",
                        "8215",
                        "20",
                        "Nos",
                        "150",
                        "",
                        "12",
                        "3000.00",
                    ],
                    [
                        "Floor cleaner",
                        "3402",
                        "10",
                        "Nos",
                        "200",
                        "",
                        "18",
                        "2000.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // 250 x 40 = 10,000 at 12% (600 a head); 20 x 250 = 5,000 at 18% (450): 15,000 taxable,
        // 1,050 a head, 2,100 tax, 17,100 in all.
        bill(
            Layout::SeveralRates,
            Drawn {
                title: TAX_INVOICE,
                name: "Malnad Paper Mart",
                address: "41, College Road, Shivamogga 577201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "MPM-240",
                date: "14/09/2026",
                place: "Karnataka",
                items: &[
                    [
                        "Notebook A4",
                        "4820",
                        "250",
                        "Nos",
                        "40.00",
                        "",
                        "12%",
                        "10,000.00",
                    ],
                    [
                        "Stapler heavy duty",
                        "8472",
                        "20",
                        "Nos",
                        "250.00",
                        "",
                        "18%",
                        "5,000.00",
                    ],
                ],
                totals: &[("Grand Total", "17,100.00")],
                summary: &[
                    [
                        "4820",
                        "10,000.00",
                        "6%",
                        "600.00",
                        "6%",
                        "600.00",
                        "1,200.00",
                    ],
                    ["8472", "5,000.00", "9%", "450.00", "9%", "450.00", "900.00"],
                    [
                        "Total",
                        "15,000.00",
                        "",
                        "1,050.00",
                        "",
                        "1,050.00",
                        "2,100.00",
                    ],
                ],
            },
            Want {
                number: "MPM-240",
                date: "2026-09-14",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Malnad Paper Mart",
                place: "Karnataka",
                taxable: "15000.00",
                cgst: "1050.00",
                sgst: "1050.00",
                tax: "2100.00",
                total: "17100.00",
                items: &[
                    [
                        "Notebook A4",
                        "4820",
                        "250",
                        "Nos",
                        "40",
                        "",
                        "12",
                        "10000.00",
                    ],
                    [
                        "Stapler heavy duty",
                        "8472",
                        "20",
                        "Nos",
                        "250",
                        "",
                        "18",
                        "5000.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // The summary has no total row, so no head's total is printed: 20 x 100 = 2,000 at 5%
        // (50 a head), 4 x 250 = 1,000 at 18% (90): 3,280 in all.
        bill(
            Layout::SeveralRates,
            Drawn {
                title: TAX_INVOICE,
                name: "Annapurna Provisions",
                address: "9, Market Street, Hassan 573201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "AP/1310",
                date: "21/09/2026",
                place: "Karnataka",
                items: &[
                    [
                        "Jaggery blocks",
                        "1701",
                        "20",
                        "Kg",
                        "100.00",
                        "",
                        "5%",
                        "2,000.00",
                    ],
                    [
                        "Glass cleaner",
                        "3402",
                        "4",
                        "Nos",
                        "250.00",
                        "",
                        "18%",
                        "1,000.00",
                    ],
                ],
                totals: &[("Grand Total", "3,280.00")],
                summary: &[
                    [
                        "1701", "2,000.00", "2.5%", "50.00", "2.5%", "50.00", "100.00",
                    ],
                    ["3402", "1,000.00", "9%", "90.00", "9%", "90.00", "180.00"],
                ],
            },
            Want {
                number: "AP/1310",
                date: "2026-09-21",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Annapurna Provisions",
                place: "Karnataka",
                total: "3280.00",
                items: &[
                    [
                        "Jaggery blocks",
                        "1701",
                        "20",
                        "Kg",
                        "100",
                        "",
                        "5",
                        "2000.00",
                    ],
                    [
                        "Glass cleaner",
                        "3402",
                        "4",
                        "Nos",
                        "250",
                        "",
                        "18",
                        "1000.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // 25 x 600 = 15,000, 5% is 750; 4 x 2,800 = 11,200, 5% is 560: 26,200 + 1,310 = 27,510.
        bill(
            Layout::InterState,
            Drawn {
                title: TAX_INVOICE,
                name: "Konkan Spices",
                address: "Gala 6, Harbour Road, Ratnagiri 415612",
                gstin: "27ZZZZZ1111Z1ZK",
                number: "KSP/88",
                date: "05-10-2026",
                place: "Karnataka (29)",
                items: &[
                    [
                        "Black pepper",
                        "0904",
                        "25",
                        "Kg",
                        "600.00",
                        "",
                        "5%",
                        "15,000.00",
                    ],
                    [
                        "Cardamom",
                        "0908",
                        "4",
                        "Kg",
                        "2,800.00",
                        "",
                        "5%",
                        "11,200.00",
                    ],
                ],
                totals: &[
                    ("750.00", "15,750.00"),
                    ("560.00", "11,760.00"),
                    ("1,310.00", "27,510.00"),
                ],
                summary: &[["26,200.00", "", "", "", "", "", ""]],
            },
            Want {
                number: "KSP/88",
                date: "2026-10-05",
                gstin: "27ZZZZZ1111Z1ZK",
                name: "Konkan Spices",
                place: "Karnataka (29)",
                taxable: "26200.00",
                igst: "1310.00",
                total: "27510.00",
                items: &[
                    [
                        "Black pepper",
                        "0904",
                        "25",
                        "Kg",
                        "600",
                        "",
                        "5",
                        "15000.00",
                    ],
                    ["Cardamom", "0908", "4", "Kg", "2800", "", "5", "11200.00"],
                ],
                ..Want::default()
            },
        ),
        // 40 x 450 = 18,000; 12% is 2,160; together 20,160.
        bill(
            Layout::InterState,
            Drawn {
                title: TAX_INVOICE,
                name: "Palar Textiles",
                address: "31, Weavers Street, Vellore 632001",
                gstin: "33ZZZZZ1111Z1ZR",
                number: "PT/2026/510",
                date: "12-10-2026",
                place: "29",
                items: &[[
                    "Cotton sheet double",
                    "6302",
                    "40",
                    "Pcs",
                    "450.00",
                    "",
                    "12%",
                    "18,000.00",
                ]],
                totals: &[("2,160.00", "20,160.00"), ("2,160.00", "20,160.00")],
                summary: &[["18,000.00", "", "", "", "", "", ""]],
            },
            Want {
                number: "PT/2026/510",
                date: "2026-10-12",
                gstin: "33ZZZZZ1111Z1ZR",
                name: "Palar Textiles",
                place: "29",
                taxable: "18000.00",
                igst: "2160.00",
                total: "20160.00",
                items: &[[
                    "Cotton sheet double",
                    "6302",
                    "40",
                    "Pcs",
                    "450",
                    "",
                    "12",
                    "18000.00",
                ]],
                ..Want::default()
            },
        ),
        // 10 x 3,200 = 32,000; 5% is 1,600; together 33,600.
        bill(
            Layout::InterState,
            Drawn {
                title: TAX_INVOICE,
                name: "Rann Salt Works",
                address: "Block C, Port Road, Gandhidham 370201",
                gstin: "24ZZZZZ1111Z1ZQ",
                number: "RSW-61",
                date: "19-10-2026",
                place: "Karnataka",
                items: &[[
                    "Industrial salt",
                    "2501",
                    "10",
                    "MT",
                    "3,200.00",
                    "",
                    "5%",
                    "32,000.00",
                ]],
                totals: &[("1,600.00", "33,600.00"), ("1,600.00", "33,600.00")],
                summary: &[["32,000.00", "", "", "", "", "", ""]],
            },
            Want {
                number: "RSW-61",
                date: "2026-10-19",
                gstin: "24ZZZZZ1111Z1ZQ",
                name: "Rann Salt Works",
                place: "Karnataka",
                taxable: "32000.00",
                igst: "1600.00",
                total: "33600.00",
                items: &[[
                    "Industrial salt",
                    "2501",
                    "10",
                    "MT",
                    "3200",
                    "",
                    "5",
                    "32000.00",
                ]],
                ..Want::default()
            },
        ),
    ]
}

#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn kinds() -> Vec<Bill> {
    const NO_TAX: &str = "BILL OF SUPPLY";
    vec![
        // 30 x 90 = 2,700; 5 x 340 = 1,700; together 4,400. No tax is charged.
        bill(
            Layout::BillOfSupply,
            Drawn {
                title: NO_TAX,
                name: "Hampi Handicrafts",
                address: "Near Bus Stand, Hosapete 583201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "HH/17",
                date: "02/11/2026",
                items: &[
                    [
                        "Clay lamp set",
                        "6912",
                        "30",
                        "Set",
                        "90.00",
                        "",
                        "",
                        "2,700.00",
                    ],
                    [
                        "Brass bell",
                        "8306",
                        "5",
                        "Nos",
                        "340.00",
                        "",
                        "",
                        "1,700.00",
                    ],
                ],
                totals: &[("Total", "4,400.00")],
                ..Drawn::default()
            },
            Want {
                number: "HH/17",
                date: "2026-11-02",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Hampi Handicrafts",
                total: "4400.00",
                items: &[
                    [
                        "Clay lamp set",
                        "6912",
                        "30",
                        "Set",
                        "90",
                        "",
                        "",
                        "2700.00",
                    ],
                    ["Brass bell", "8306", "5", "Nos", "340", "", "", "1700.00"],
                ],
                ..Want::default()
            },
        ),
        // The supplier has no GSTIN; the only one on the bill is the buyer's. 50 x 25 = 1,250.
        bill(
            Layout::BillOfSupply,
            Drawn {
                title: NO_TAX,
                name: "Tunga Jute Bags",
                address: "3rd Cross, Fort Road, Shivamogga 577202",
                number: "58",
                date: "04/11/2026",
                items: &[[
                    "Jute bag printed",
                    "4202",
                    "50",
                    "Nos",
                    "25.00",
                    "",
                    "",
                    "1,250.00",
                ]],
                totals: &[("Total", "1,250.00")],
                ..Drawn::default()
            },
            Want {
                number: "58",
                date: "2026-11-04",
                name: "Tunga Jute Bags",
                total: "1250.00",
                items: &[[
                    "Jute bag printed",
                    "4202",
                    "50",
                    "Nos",
                    "25",
                    "",
                    "",
                    "1250.00",
                ]],
                ..Want::default()
            },
        ),
        // 200 x 32.50 = 6,500; 60 x 48 = 2,880; 15 x 110 = 1,650; together 11,030.
        bill(
            Layout::BillOfSupply,
            Drawn {
                title: NO_TAX,
                name: "Bhadra Farm Produce",
                address: "Yard 14, Tarikere Road, Chikkamagaluru 577101",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "BFP/2026-27/311",
                date: "09/11/2026",
                items: &[
                    [
                        "Onion loose",
                        "0703",
                        "200",
                        "Kg",
                        "32.50",
                        "",
                        "",
                        "6,500.00",
                    ],
                    [
                        "Fresh milk",
                        "0401",
                        "60",
                        "Ltr",
                        "48.00",
                        "",
                        "",
                        "2,880.00",
                    ],
                    ["Coconut", "0801", "15", "Doz", "110.00", "", "", "1,650.00"],
                ],
                totals: &[("Total", "11,030.00")],
                ..Drawn::default()
            },
            Want {
                number: "BFP/2026-27/311",
                date: "2026-11-09",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Bhadra Farm Produce",
                total: "11030.00",
                items: &[
                    [
                        "Onion loose",
                        "0703",
                        "200",
                        "Kg",
                        "32.5",
                        "",
                        "",
                        "6500.00",
                    ],
                    ["Fresh milk", "0401", "60", "Ltr", "48", "", "", "2880.00"],
                    ["Coconut", "0801", "15", "Doz", "110", "", "", "1650.00"],
                ],
                ..Want::default()
            },
        ),
        // 25,000 at 9% is 2,250 a head; together 29,500.
        bill(
            Layout::Service,
            Drawn {
                title: TAX_INVOICE,
                name: "Tungabhadra Consultants",
                address: "2nd Floor, Park Road, Ballari 583101",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "TC/Q1/09",
                date: "30/06/2026",
                items: &[[
                    "Accounts writing for|April to June 2026",
                    "9982",
                    "",
                    "",
                    "",
                    "",
                    "18%",
                    "25,000.00",
                ]],
                totals: &[
                    ("Total before tax", "25,000.00"),
                    ("Central Tax @ 9%", "2,250.00"),
                    ("State Tax @ 9%", "2,250.00"),
                    ("Total amount after tax", "29,500.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "TC/Q1/09",
                date: "2026-06-30",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Tungabhadra Consultants",
                taxable: "25000.00",
                cgst: "2250.00",
                sgst: "2250.00",
                total: "29500.00",
                items: &[[
                    "Accounts writing for April to June 2026",
                    "9982",
                    "",
                    "",
                    "",
                    "",
                    "18",
                    "25000.00",
                ]],
                ..Want::default()
            },
        ),
        // 8,000 + 4,500 = 12,500; 18% is 2,250; together 14,750.
        bill(
            Layout::Service,
            Drawn {
                title: TAX_INVOICE,
                name: "Vembanad Digital Services",
                address: "Door 5, Jetty Road, Kochi 682001",
                gstin: "32ZZZZZ1111Z1ZT",
                number: "VDS-2026-14",
                date: "17/07/2026",
                items: &[
                    ["Website upkeep", "9983", "", "", "", "", "18%", "8,000.00"],
                    ["Mail hosting", "9984", "", "", "", "", "18%", "4,500.00"],
                ],
                totals: &[
                    ("Total before tax", "12,500.00"),
                    ("Integrated Tax @ 18%", "2,250.00"),
                    ("Total amount after tax", "14,750.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "VDS-2026-14",
                date: "2026-07-17",
                gstin: "32ZZZZZ1111Z1ZT",
                name: "Vembanad Digital Services",
                taxable: "12500.00",
                igst: "2250.00",
                total: "14750.00",
                items: &[
                    ["Website upkeep", "9983", "", "", "", "", "18", "8000.00"],
                    ["Mail hosting", "9984", "", "", "", "", "18", "4500.00"],
                ],
                ..Want::default()
            },
        ),
        // Figures closed with a stroke. 10,000 at 9% is 900 a head; together 11,800.
        bill(
            Layout::Service,
            Drawn {
                title: TAX_INVOICE,
                name: "Hemavathi Transport Services",
                address: "88, Bypass Road, Hassan 573201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "HTS/204",
                date: "28/07/2026",
                items: &[[
                    "Goods carriage Hassan to Mysuru",
                    "9965",
                    "",
                    "",
                    "",
                    "",
                    "18%",
                    "10,000/-",
                ]],
                totals: &[
                    ("Total before tax", "10,000/-"),
                    ("Central Tax @ 9%", "900/-"),
                    ("State Tax @ 9%", "900/-"),
                    ("Total amount after tax", "11,800/-"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "HTS/204",
                date: "2026-07-28",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Hemavathi Transport Services",
                taxable: "10000.00",
                cgst: "900.00",
                sgst: "900.00",
                total: "11800.00",
                items: &[[
                    "Goods carriage Hassan to Mysuru",
                    "9965",
                    "",
                    "",
                    "",
                    "",
                    "18",
                    "10000.00",
                ]],
                ..Want::default()
            },
        ),
        // 10 x 99.90 = 999.00 less 5% = 949.05; 3 x 45.50 = 136.50; together 1,085.55; 9% is
        // 97.6995, printed 97.70 a head; 1,280.95 is rounded up by 0.05.
        bill(
            Layout::DiscountRoundOff,
            Drawn {
                title: TAX_INVOICE,
                name: "Chamundi Electricals",
                address: "Shop 4, Temple Road, Mysuru 570001",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "CE-2026-140",
                date: "06/08/2026",
                items: &[
                    [
                        "LED bulb 9 W",
                        "8539",
                        "10",
                        "Nos",
                        "99.90",
                        "5%",
                        "18%",
                        "949.05",
                    ],
                    [
                        "Extension cord",
                        "8544",
                        "3",
                        "Nos",
                        "45.50",
                        "",
                        "18%",
                        "136.50",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "1,085.55"),
                    ("CGST @ 9%", "97.70"),
                    ("SGST @ 9%", "97.70"),
                    ("Round Off", "(+) 0.05"),
                    ("Net Payable", "1,281.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "CE-2026-140",
                date: "2026-08-06",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Chamundi Electricals",
                taxable: "1085.55",
                cgst: "97.70",
                sgst: "97.70",
                round_off: "0.05",
                total: "1281.00",
                items: &[
                    [
                        "LED bulb 9 W",
                        "8539",
                        "10",
                        "Nos",
                        "99.9",
                        "5%",
                        "18",
                        "949.05",
                    ],
                    [
                        "Extension cord",
                        "8544",
                        "3",
                        "Nos",
                        "45.5",
                        "",
                        "18",
                        "136.50",
                    ],
                ],
                ..Want::default()
            },
        ),
        // The discount is an amount under a heading that says only `Disc.`: 4 x 500 - 100 =
        // 1,900; 1 x 1,250.50 - 50.50 = 1,200; together 3,100; 18% is 558; 3,658 in all.
        bill(
            Layout::DiscountRoundOff,
            Drawn {
                title: TAX_INVOICE,
                name: "Aravalli Sports",
                address: "Plot 9, Stadium Road, Ajmer 305001",
                gstin: "08ZZZZZ1111Z1ZK",
                number: "AS/77",
                date: "13/08/2026",
                items: &[
                    [
                        "Cricket bat junior",
                        "9506",
                        "4",
                        "Nos",
                        "500.00",
                        "100.00",
                        "18%",
                        "1,900.00",
                    ],
                    [
                        "Carrom board",
                        "9504",
                        "1",
                        "Nos",
                        "1,250.50",
                        "50.50",
                        "18%",
                        "1,200.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "3,100.00"),
                    ("IGST @ 18%", "558.00"),
                    ("Net Payable", "3,658.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "AS/77",
                date: "2026-08-13",
                gstin: "08ZZZZZ1111Z1ZK",
                name: "Aravalli Sports",
                taxable: "3100.00",
                igst: "558.00",
                total: "3658.00",
                items: &[
                    [
                        "Cricket bat junior",
                        "9506",
                        "4",
                        "Nos",
                        "500",
                        "Rs 100.00",
                        "18",
                        "1900.00",
                    ],
                    [
                        "Carrom board",
                        "9504",
                        "1",
                        "Nos",
                        "1250.5",
                        "Rs 50.50",
                        "18",
                        "1200.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // A discount on the whole bill: 25 x 200 = 5,000 less 500 = 4,500; 9% is 405 a head;
        // 5,310.00 needs no rounding, printed as a round-off of nothing.
        bill(
            Layout::DiscountRoundOff,
            Drawn {
                title: TAX_INVOICE,
                name: "Kaveri Stationers",
                address: "12, Lake Road, Mysuru 570001",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "KS/118",
                date: "24/08/2026",
                items: &[[
                    "Desk calendar",
                    "4910",
                    "25",
                    "Nos",
                    "200.00",
                    "",
                    "18%",
                    "5,000.00",
                ]],
                totals: &[
                    ("Sub Total", "5,000.00"),
                    ("Discount 10%", "500.00"),
                    ("Taxable Value", "4,500.00"),
                    ("CGST @ 9%", "405.00"),
                    ("SGST @ 9%", "405.00"),
                    ("Round Off", "0.00"),
                    ("Net Payable", "5,310.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "KS/118",
                date: "2026-08-24",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Kaveri Stationers",
                taxable: "4500.00",
                cgst: "405.00",
                sgst: "405.00",
                round_off: "0.00",
                total: "5310.00",
                items: &[[
                    "Desk calendar",
                    "4910",
                    "25",
                    "Nos",
                    "200",
                    "",
                    "18",
                    "5000.00",
                ]],
                ..Want::default()
            },
        ),
    ]
}

#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn rest() -> Vec<Bill> {
    const BOTH: &str = "कर बीजक / TAX INVOICE";
    vec![
        // 12 x 250 = 3,000; 6% is 180 a head; together 3,360.
        bill(
            Layout::HindiEnglish,
            Drawn {
                title: BOTH,
                name: "Yamuna Book Depot",
                address: "18, Chowk Road, Agra 282003",
                gstin: "09ZZZZZ1111Z1ZI",
                number: "YBD/42",
                date: "07/09/2026",
                place: "Uttar Pradesh",
                items: &[[
                    "Atlas school edition",
                    "4905",
                    "12",
                    "Nos",
                    "250.00",
                    "",
                    "12%",
                    "3,000.00",
                ]],
                totals: &[
                    ("कर योग्य मूल्य / Taxable Value", "3,000.00"),
                    ("CGST @ 6%", "180.00"),
                    ("SGST @ 6%", "180.00"),
                    ("कुल योग / Grand Total", "\u{20b9} 3,360.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "YBD/42",
                date: "2026-09-07",
                gstin: "09ZZZZZ1111Z1ZI",
                name: "Yamuna Book Depot",
                place: "Uttar Pradesh",
                taxable: "3000.00",
                cgst: "180.00",
                sgst: "180.00",
                total: "3360.00",
                items: &[[
                    "Atlas school edition",
                    "4905",
                    "12",
                    "Nos",
                    "250",
                    "",
                    "12",
                    "3000.00",
                ]],
                ..Want::default()
            },
        ),
        // Two names on the letterhead, one in each script. 8 x 1,500 = 12,000; 18% is 2,160.
        bill(
            Layout::HindiEnglish,
            Drawn {
                title: BOTH,
                name: "Gomti Pumps",
                address: "गोमती पम्प्स",
                gstin: "09ZZZZZ1111Z1ZI",
                number: "GP-19",
                date: "11/09/2026",
                place: "Karnataka",
                items: &[[
                    "पानी पम्प Water pump",
                    "8413",
                    "8",
                    "Nos",
                    "1,500.00",
                    "",
                    "18%",
                    "12,000.00",
                ]],
                totals: &[
                    ("कर योग्य मूल्य / Taxable Value", "12,000.00"),
                    ("IGST @ 18%", "2,160.00"),
                    ("कुल योग / Grand Total", "\u{20b9} 14,160.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "GP-19",
                date: "2026-09-11",
                gstin: "09ZZZZZ1111Z1ZI",
                name: "Gomti Pumps",
                place: "Karnataka",
                taxable: "12000.00",
                igst: "2160.00",
                total: "14160.00",
                items: &[[
                    "पानी पम्प Water pump",
                    "8413",
                    "8",
                    "Nos",
                    "1500",
                    "",
                    "18",
                    "12000.00",
                ]],
                ..Want::default()
            },
        ),
        // 40 x 75 = 3,000; 100 x 12 = 1,200; together 4,200; 5% is 210; 4,410 in all.
        bill(
            Layout::HindiEnglish,
            Drawn {
                title: BOTH,
                name: "Yamuna Book Depot",
                address: "18, Chowk Road, Agra 282003",
                gstin: "09ZZZZZ1111Z1ZI",
                number: "YBD/57",
                date: "18/09/2026",
                place: "Karnataka",
                items: &[
                    [
                        "Khadi towel",
                        "6302",
                        "40",
                        "Pcs",
                        "75.00",
                        "",
                        "5%",
                        "3,000.00",
                    ],
                    [
                        "Agarbatti packet",
                        "3307",
                        "100",
                        "Pkt",
                        "12.00",
                        "",
                        "5%",
                        "1,200.00",
                    ],
                ],
                totals: &[
                    ("कर योग्य मूल्य", "4,200.00"),
                    ("IGST @ 5%", "210.00"),
                    ("कुल योग", "4,410.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "YBD/57",
                date: "2026-09-18",
                gstin: "09ZZZZZ1111Z1ZI",
                name: "Yamuna Book Depot",
                place: "Karnataka",
                taxable: "4200.00",
                igst: "210.00",
                total: "4410.00",
                items: &[
                    ["Khadi towel", "6302", "40", "Pcs", "75", "", "5", "3000.00"],
                    [
                        "Agarbatti packet",
                        "3307",
                        "100",
                        "Pkt",
                        "12",
                        "",
                        "5",
                        "1200.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // Letterhead and headings on both pages, the first page carried forward. 1,000 + 600 +
        // 450 + 800 + 750 + 400 = 4,000; 9% is 360 a head; 4,720 in all.
        bill(
            Layout::MultiPage,
            Drawn {
                title: TAX_INVOICE,
                name: "Deccan Hardware Stores",
                address: "55, Gandhi Road, Kalaburagi 585101",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "DHS/3001",
                date: "01/12/2026",
                items: &[
                    [
                        "Door hinge 4 inch",
                        "8302",
                        "20",
                        "Nos",
                        "50.00",
                        "",
                        "18%",
                        "1,000.00",
                    ],
                    [
                        "Tower bolt|steel finish",
                        "8302",
                        "10",
                        "Nos",
                        "60.00",
                        "",
                        "18%",
                        "600.00",
                    ],
                    [
                        "Wood screw box",
                        "7318",
                        "15",
                        "Box",
                        "30.00",
                        "",
                        "18%",
                        "450.00",
                    ],
                    [
                        "Padlock 50 mm",
                        "8301",
                        "4",
                        "Nos",
                        "200.00",
                        "",
                        "18%",
                        "800.00",
                    ],
                    [
                        "Paint brush 3 inch",
                        "9603",
                        "25",
                        "Nos",
                        "30.00",
                        "",
                        "18%",
                        "750.00",
                    ],
                    [
                        "Sand paper",
                        "6805",
                        "80",
                        "Pcs",
                        "5.00",
                        "",
                        "18%",
                        "400.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "4,000.00"),
                    ("CGST @ 9%", "360.00"),
                    ("SGST @ 9%", "360.00"),
                    ("Grand Total", "4,720.00"),
                ],
                summary: &[["heading", "2,050.00", "", "", "", "", ""]],
                ..Drawn::default()
            },
            Want {
                number: "DHS/3001",
                date: "2026-12-01",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Deccan Hardware Stores",
                taxable: "4000.00",
                cgst: "360.00",
                sgst: "360.00",
                total: "4720.00",
                items: &[
                    [
                        "Door hinge 4 inch",
                        "8302",
                        "20",
                        "Nos",
                        "50",
                        "",
                        "18",
                        "1000.00",
                    ],
                    [
                        "Tower bolt steel finish",
                        "8302",
                        "10",
                        "Nos",
                        "60",
                        "",
                        "18",
                        "600.00",
                    ],
                    [
                        "Wood screw box",
                        "7318",
                        "15",
                        "Box",
                        "30",
                        "",
                        "18",
                        "450.00",
                    ],
                    [
                        "Padlock 50 mm",
                        "8301",
                        "4",
                        "Nos",
                        "200",
                        "",
                        "18",
                        "800.00",
                    ],
                    [
                        "Paint brush 3 inch",
                        "9603",
                        "25",
                        "Nos",
                        "30",
                        "",
                        "18",
                        "750.00",
                    ],
                    ["Sand paper", "6805", "80", "Pcs", "5", "", "18", "400.00"],
                ],
                ..Want::default()
            },
        ),
        // The second page repeats no heading. 2,400 + 1,500 + 900 + 1,200 = 6,000; 18% is 1,080.
        bill(
            Layout::MultiPage,
            Drawn {
                title: TAX_INVOICE,
                name: "Palar Textiles",
                address: "31, Weavers Street, Vellore 632001",
                gstin: "33ZZZZZ1111Z1ZR",
                number: "PT/2026/644",
                date: "08/12/2026",
                items: &[
                    [
                        "Curtain cloth",
                        "5407",
                        "24",
                        "Mtr",
                        "100.00",
                        "",
                        "18%",
                        "2,400.00",
                    ],
                    [
                        "Sofa cover",
                        "6304",
                        "5",
                        "Nos",
                        "300.00",
                        "",
                        "18%",
                        "1,500.00",
                    ],
                    [
                        "Table runner",
                        "6304",
                        "6",
                        "Nos",
                        "150.00",
                        "",
                        "18%",
                        "900.00",
                    ],
                    [
                        "Door mat coir",
                        "5702",
                        "12",
                        "Nos",
                        "100.00",
                        "",
                        "18%",
                        "1,200.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "6,000.00"),
                    ("IGST @ 18%", "1,080.00"),
                    ("Grand Total", "7,080.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "PT/2026/644",
                date: "2026-12-08",
                gstin: "33ZZZZZ1111Z1ZR",
                name: "Palar Textiles",
                taxable: "6000.00",
                igst: "1080.00",
                total: "7080.00",
                items: &[
                    [
                        "Curtain cloth",
                        "5407",
                        "24",
                        "Mtr",
                        "100",
                        "",
                        "18",
                        "2400.00",
                    ],
                    ["Sofa cover", "6304", "5", "Nos", "300", "", "18", "1500.00"],
                    [
                        "Table runner",
                        "6304",
                        "6",
                        "Nos",
                        "150",
                        "",
                        "18",
                        "900.00",
                    ],
                    [
                        "Door mat coir",
                        "5702",
                        "12",
                        "Nos",
                        "100",
                        "",
                        "18",
                        "1200.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // All items on the first page, the totals alone on the second. 1,750 + 640 = 2,390; 9%
        // is 215.10 a head; 2,820.20 is rounded down by 0.20.
        bill(
            Layout::MultiPage,
            Drawn {
                title: TAX_INVOICE,
                name: "Chamundi Electricals",
                address: "Shop 4, Temple Road, Mysuru 570001",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "CE-2026-301",
                date: "15/12/2026",
                items: &[
                    [
                        "Ceiling fan 1200 mm",
                        "8414",
                        "1",
                        "Nos",
                        "1,750.00",
                        "",
                        "18%",
                        "1,750.00",
                    ],
                    [
                        "Switch board 6 way",
                        "8537",
                        "4",
                        "Nos",
                        "160.00",
                        "",
                        "18%",
                        "640.00",
                    ],
                ],
                totals: &[
                    ("Taxable Value", "2,390.00"),
                    ("CGST @ 9%", "215.10"),
                    ("SGST @ 9%", "215.10"),
                    ("Less: Round Off", "0.20"),
                    ("Grand Total", "2,820.00"),
                ],
                summary: &[["totals", "", "", "", "", "", ""]],
                ..Drawn::default()
            },
            Want {
                number: "CE-2026-301",
                date: "2026-12-15",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Chamundi Electricals",
                taxable: "2390.00",
                cgst: "215.10",
                sgst: "215.10",
                round_off: "-0.20",
                total: "2820.00",
                items: &[
                    [
                        "Ceiling fan 1200 mm",
                        "8414",
                        "1",
                        "Nos",
                        "1750",
                        "",
                        "18",
                        "1750.00",
                    ],
                    [
                        "Switch board 6 way",
                        "8537",
                        "4",
                        "Nos",
                        "160",
                        "",
                        "18",
                        "640.00",
                    ],
                ],
                ..Want::default()
            },
        ),
        // Dal at 5% under a purchase order's date. 100 x 98 = 9,800; 2.5% is 245 a head; 10,290.
        bill(
            Layout::TwoColumnHead,
            Drawn {
                title: TAX_INVOICE,
                name: "Annapurna Provisions",
                address: "9, Market Street, Hassan 573201",
                gstin: "29ZZZZZ1111Z1ZG",
                number: "AP/1402",
                date: "05-Oct-2026",
                place: "Karnataka",
                items: &[[
                    "Moong dal|grade A, 50 kg bags",
                    "0713",
                    "100",
                    "Kg",
                    "98.00",
                    "",
                    "5%",
                    "9,800.00",
                ]],
                totals: &[
                    ("Taxable Value", "9,800.00"),
                    ("CGST @ 2.5%", "245.00"),
                    ("SGST @ 2.5%", "245.00"),
                    ("Grand Total", "10,290.00"),
                ],
                ..Drawn::default()
            },
            Want {
                number: "AP/1402",
                date: "2026-10-05",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "Annapurna Provisions",
                place: "Karnataka",
                taxable: "9800.00",
                cgst: "245.00",
                sgst: "245.00",
                total: "10290.00",
                items: &[[
                    "Moong dal grade A, 50 kg bags",
                    "0713",
                    "100",
                    "Kg",
                    "98",
                    "",
                    "5",
                    "9800.00",
                ]],
                ..Want::default()
            },
        ),
    ]
}
