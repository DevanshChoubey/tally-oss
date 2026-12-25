//! The address the goods or services of a sale are delivered to, where it is not the buyer's (round
//! s111).
//!
//! Rule 46 of the CGST Rules asks a tax invoice for the "address of delivery where the same is
//! different from the place of supply" (clause (o)), and of an unregistered recipient for "the
//! address of delivery, along with the name of the State and its code" (clauses (e) and (f))
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25). No
//! voucher recorded one before, so it is kept in the sale's extra fields.
//!
//! The place of supply stays what the sale says: which State it is for goods delivered elsewhere
//! depends on who directed the delivery (IGST Act s.10(1)(a) and (b)), and is the user's to enter.
//!
//! e-Invoice. FORM GST INV-1, annexure A 1.0 "Ship To Details"
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25), makes the
//! legal name of the entity shipped to, address 1, the place, the PIN code and the State code
//! mandatory once the section is given. The place, the PIN code and the name are entered on their
//! own: neither is read out of the one-line address. The form has the GSTIN optional, but it is
//! asked for here: "the GSTN has mandated the entry of the Ship-To GSTIN for transactions where the
//! Ship to address is different from the Bill to address" (Advisory No. 661, as quoted on
//! <https://help.tallysolutions.com/generate-irn-print-qr-code/>, read 2026-12-25; the advisory itself
//! could not be opened), and an unregistered consignee "will be reported as Unregistered Person
//! (URP)" (same page), which the user says, as nothing else does. With a particular missing the
//! e-invoice is refused and the particular named.
//!
//! e-Way bill JSON. Refused. What this repository records of the e-way bill system's Generate page
//! (`ledgerly_gst_formats::ewb`) has the transaction types and `actToStateCode`, but not whether the
//! `to` name and address are then the buyer's or the consignee's, nor the field that takes the
//! Ship-To GSTIN; that page could not be opened on 2026-12-25.
//!
//! Imported vouchers keep the consignee and dispatch-from details of the other program as they
//! came. Nothing here reads them, so where one says something else than the buyer's own details
//! (or the company's, for the dispatch), the export is refused with the detail named. Ledgerly
//! itself records no despatch address.

use ledgerly_core::{Gstin, StateCode};
use ledgerly_gst_formats::einvoice::{EInvParty, EInvState};
use ledgerly_model::{Address, Books, Voucher};
use ledgerly_print::pdf::DeliveryAddress;

/// The extra field of a sale that holds the address of delivery, on one line.
pub const DELIVERY_ADDRESS_KEY: &str = "gst.delivery.address";

/// The extra field of a sale that holds the state code of the address of delivery.
pub const DELIVERY_STATE_KEY: &str = "gst.delivery.state";

/// The extra field of a sale that holds the legal name of the entity the supply is delivered to.
pub const DELIVERY_NAME_KEY: &str = "gst.delivery.name";

/// The extra field of a sale that holds the place (city, town or village) of delivery.
pub const DELIVERY_PLACE_KEY: &str = "gst.delivery.place";

/// The extra field of a sale that holds the PIN code of the address of delivery.
pub const DELIVERY_PIN_KEY: &str = "gst.delivery.pin";

/// The extra field of a sale that holds the GSTIN at the address of delivery, or [`URP`].
pub const DELIVERY_GSTIN_KEY: &str = "gst.delivery.gstin";

/// What the GSTIN of an unregistered person is given as.
pub const URP: &str = "URP";

/// Every key of the address of delivery.
const KEYS: [&str; 6] = [
    DELIVERY_ADDRESS_KEY,
    DELIVERY_STATE_KEY,
    DELIVERY_NAME_KEY,
    DELIVERY_PLACE_KEY,
    DELIVERY_PIN_KEY,
    DELIVERY_GSTIN_KEY,
];

/// The six-digit PIN code `text` is (100000 to 999999), or `None`.
#[must_use]
pub fn delivery_pin(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = text.len() == 6 && text.bytes().all(|b| b.is_ascii_digit());
    let pin = digits.then(|| text.parse::<u32>().ok()).flatten()?;
    (100_000..=999_999).contains(&pin).then_some(pin)
}

/// The GSTIN at an address of delivery as it is kept, in capitals: a valid GSTIN or [`URP`]; `None`
/// for anything else.
#[must_use]
pub fn delivery_gstin(text: &str) -> Option<String> {
    let text = text.trim().to_ascii_uppercase();
    (text == URP || Gstin::parse(&text).is_ok()).then_some(text)
}

/// The words of extra field `key` of `v`, when it has any.
fn text_of<'a>(v: &'a Voucher, key: &str) -> Option<&'a str> {
    let text = v.rare.extra.get(key).map(|t| t.trim());
    text.filter(|t| !t.is_empty())
}

/// Whether `v` records an address of delivery of its own, in whole or in part.
pub(crate) fn is_recorded(v: &Voucher) -> bool {
    KEYS.iter().any(|key| v.rare.extra.contains_key(*key))
}

/// The State of the address of delivery of `v`.
fn state_of(v: &Voucher) -> Option<StateCode> {
    let code = text_of(v, DELIVERY_STATE_KEY)?.parse::<u8>().ok()?;
    StateCode::new(code).ok()
}

/// An address of delivery as it prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// The name when it is not the buyer's, the address, the place and the PIN code.
    address: String,
    state: StateCode,
}

impl Recorded {
    /// It, for the invoice's print.
    pub(crate) fn printed(&self) -> DeliveryAddress<'_> {
        DeliveryAddress {
            address: &self.address,
            state: self.state,
        }
    }
}

/// `address` followed by the place and the PIN code, each only when `address` does not already say it.
fn whole_address(address: &str, place: Option<&str>, pin: Option<&str>) -> String {
    let not_place = |c: char| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '-' | '.');
    let says_place = |place: &str| {
        address
            .split(',')
            .any(|part| part.trim_matches(not_place).to_lowercase() == place.to_lowercase())
    };
    let says_pin = |pin: &str| {
        address
            .split(|c: char| !c.is_ascii_digit())
            .any(|number| number == pin)
    };
    let mut out = address.to_owned();
    if let Some(place) = place.filter(|p| !says_place(p)) {
        out.push_str(", ");
        out.push_str(place);
    }
    if let Some(pin) = pin.filter(|p| !says_pin(p)) {
        out.push(' ');
        out.push_str(pin);
    }
    out
}

/// The address of delivery `v` records, for its print; `None` when it records none.
///
/// # Errors
/// What is missing or cannot be read of one that is recorded in part.
pub(crate) fn recorded(books: &Books, v: &Voucher) -> Result<Option<Recorded>, String> {
    if !is_recorded(v) {
        return Ok(None);
    }
    let address = text_of(v, DELIVERY_ADDRESS_KEY).ok_or(
        "the sale records other details of an address of delivery and not the address; open it and \
         enter the address in More details",
    )?;
    let state = state_of(v).ok_or(
        "the address of delivery has no State, and rule 46 of the CGST Rules asks for the State \
         and its code; open the sale and enter it in More details",
    )?;
    let mut address = whole_address(
        address,
        text_of(v, DELIVERY_PLACE_KEY),
        text_of(v, DELIVERY_PIN_KEY),
    );
    let buyer = v.party.and_then(|p| books.masters.ledgers.get(&p));
    let is_buyer = |name: &str| buyer.is_some_and(|b| b.name.trim().eq_ignore_ascii_case(name));
    if let Some(name) = text_of(v, DELIVERY_NAME_KEY).filter(|n| !is_buyer(n)) {
        address = format!("{name}, {address}");
    }
    Ok(Some(Recorded { address, state }))
}

/// The particulars FORM GST INV-1 asks of a ship-to block that `v` does not record (module docs).
fn missing(v: &Voucher) -> Vec<&'static str> {
    [
        (DELIVERY_NAME_KEY, "the name delivered to"),
        (DELIVERY_ADDRESS_KEY, "the address"),
        (DELIVERY_PLACE_KEY, "the place (city, town or village)"),
        (DELIVERY_PIN_KEY, "the PIN code"),
        (DELIVERY_STATE_KEY, "the State"),
        (
            DELIVERY_GSTIN_KEY,
            "the GSTIN (URP when who receives it is not registered)",
        ),
    ]
    .into_iter()
    .filter_map(|(key, what)| text_of(v, key).is_none().then_some(what))
    .collect()
}

/// The `ShipDtls` of `v`, or `None` when it records no address of delivery.
///
/// # Errors
/// The particulars missing from the address of delivery or not in their shape, and a consignee or
/// dispatch detail kept from an import that nothing here can write (module docs).
pub(crate) fn ship_to(books: &Books, v: &Voucher) -> Result<Option<EInvParty>, String> {
    if let Some(detail) = other_place_imported(books, v) {
        return Err(format!(
            "{detail}, which the e-invoice JSON would leave out; make this e-invoice on the portal"
        ));
    }
    if !is_recorded(v) {
        return Ok(None);
    }
    let lacks = missing(v);
    let (Some(name), Some(address), Some(place), Some(pin), Some(gstin)) = (
        text_of(v, DELIVERY_NAME_KEY),
        text_of(v, DELIVERY_ADDRESS_KEY),
        text_of(v, DELIVERY_PLACE_KEY),
        text_of(v, DELIVERY_PIN_KEY),
        text_of(v, DELIVERY_GSTIN_KEY),
    ) else {
        return Err(not_complete(&lacks));
    };
    if !lacks.is_empty() {
        return Err(not_complete(&lacks));
    }
    let state = state_of(v).ok_or("the State of the address of delivery is not a State code")?;
    let pin = delivery_pin(pin).ok_or_else(|| {
        format!("the PIN code {pin} of the address of delivery is not six digits")
    })?;
    let gstin = delivery_gstin(gstin)
        .ok_or_else(|| format!("{gstin}, given for the address of delivery, is not a GSTIN"))?;
    Ok(Some(EInvParty {
        // `None` is written as URP.
        gstin: Gstin::parse(&gstin).ok(),
        legal_name: name.to_owned(),
        trade_name: None,
        address1: address.to_owned(),
        address2: None,
        location: place.to_owned(),
        pin,
        state: EInvState::State(state),
        phone: None,
        email: None,
    }))
}

fn not_complete(lacks: &[&str]) -> String {
    format!(
        "the address of delivery lacks {}, which the e-invoice's Ship To Details need; open the \
         voucher and enter it in More details",
        lacks.join(", ")
    )
}

/// Why no e-way bill JSON is written for `v`, whose goods go to or start from another place than the
/// parties' own; `None` when nothing says so.
pub(crate) fn no_eway_json(books: &Books, v: &Voucher) -> Option<String> {
    if is_recorded(v) {
        return Some(
            "it is delivered to an address other than the buyer's, and an e-way bill JSON with a \
             separate ship-to place is not written: how the file names the ship-to place and its \
             GSTIN could not be confirmed. Make it on the e-way bill portal"
                .to_owned(),
        );
    }
    other_place_imported(books, v).map(|detail| {
        format!(
            "{detail}, which the e-way bill JSON would leave out; make it on the e-way bill portal"
        )
    })
}

/// The words of an address that a kept detail may repeat.
fn add_address(own: &mut Vec<String>, address: &Address) {
    own.extend(address.lines.iter().cloned());
    own.extend(address.pincode.clone());
    own.extend(address.state.map(|s| s.name().to_owned()));
    own.push(address.country.clone());
    own.push("India".to_owned());
}

/// What the buyer of `v` is called and where it is.
fn buyer_facts(books: &Books, v: &Voucher) -> Vec<String> {
    let mut own = Vec::new();
    let Some(buyer) = v.party.and_then(|p| books.masters.ledgers.get(&p)) else {
        return own;
    };
    own.push(buyer.name.clone());
    if let Some(details) = buyer.party_on(v.date) {
        own.extend(details.gstin.as_ref().map(|g| g.as_str().to_owned()));
        own.extend(details.state.map(|s| s.name().to_owned()));
        add_address(&mut own, &details.address);
    }
    own
}

/// What the company is called and where it is.
fn company_facts(books: &Books) -> Vec<String> {
    let company = &books.company;
    let mut own = vec![company.name.clone(), company.state.name().to_owned()];
    own.extend(company.mailing_name.clone());
    for registration in &company.registrations {
        own.push(registration.gstin.as_str().to_owned());
        own.push(registration.state.name().to_owned());
    }
    add_address(&mut own, &company.address);
    own
}

/// The first consignee or dispatch-from detail an import kept on `v` that says something else than
/// the buyer's or the company's own details, named with its value.
fn other_place_imported(books: &Books, v: &Voucher) -> Option<String> {
    let kept = |prefix: &str| {
        let found = v.rare.extra.iter().filter_map(|(key, value)| {
            let value = value.trim_matches(|c: char| c.is_whitespace() || c.is_control());
            let says = !value.is_empty() && !value.eq_ignore_ascii_case("not applicable");
            (key.starts_with(prefix) && says).then(|| (key.clone(), value.to_owned()))
        });
        found.collect::<Vec<_>>()
    };
    let other = |details: Vec<(String, String)>, own: Vec<String>| {
        details
            .into_iter()
            .find(|(_, value)| !own.iter().any(|o| o.trim().eq_ignore_ascii_case(value)))
    };
    // What this program records of the delivery replaces the consignee's details.
    let consignee = if is_recorded(v) {
        Vec::new()
    } else {
        kept("CONSIGNEE")
    };
    other(consignee, buyer_facts(books, v))
        .or_else(|| other(kept("DISPATCHFROM"), company_facts(books)))
        .map(|(key, value)| {
            format!("the voucher was imported with another place of delivery or dispatch ({key}: {value})")
        })
}
