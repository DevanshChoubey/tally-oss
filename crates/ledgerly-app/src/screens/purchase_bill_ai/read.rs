//! The bill photo screen's half on the worker: the file, the gate's read and the engine's check.

use crate::i18n::tf;

use super::{
    AiGate, Api, BillLine, BillRead, BillView, CancelToken, Checked, CloudBillChoice,
    CloudBillConsent, DrCr, DraftCheck, DraftEdits, EventSeq, LedgerId, Lists, Outcome, Photo,
    Proposal, ProviderPlace, ReadDone, RejectedField, VoucherDraft, lit, needs_review,
    printed_head, unsupported_text,
};

/// The file name of `path`, as the AI log keeps it.
pub(super) fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Reads the file at `path` on the worker: the file, the gate's read, and the engine's check.
pub(super) fn read(
    api: &mut Api,
    path: &std::path::Path,
    cancel: &CancelToken,
    again: bool,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let file = file_name(path);
    let gate = api.ai_gate(ledgerly_api::AiFeature::BillReading)?;
    let place = match &gate {
        AiGate::Ready(info) => info.place,
        // A PDF with words of its own is read without a model.
        AiGate::NotInstalled(_) => ProviderPlace::ThisComputer,
        AiGate::NotChosen | AiGate::Off | AiGate::FeatureOff | AiGate::NotConfigured(_) => {
            return Ok(ReadDone::Refused(gate));
        }
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Ok(ReadDone::FileError(
                file,
                format!("{} {e}", lit("the file could not be opened:")),
            ));
        }
    };
    // Opened here first: a file that does not open never reaches the assistant or its log.
    let photo = match Photo::open(file.clone(), &bytes, cancel) {
        Ok(photo) => photo,
        Err(None) => return Ok(ReadDone::Cancelled),
        Err(Some(reason)) => return Ok(ReadDone::FileError(file, reason)),
    };
    let pictures = photo.pictures();
    if matches!(gate, AiGate::NotInstalled(_)) && !pictures.is_empty() {
        return Ok(ReadDone::NeedsModels(needs_models(&photo, &pictures)));
    }
    let place = match place {
        ProviderPlace::Test if pictures.is_empty() => ProviderPlace::ThisComputer,
        ProviderPlace::ThisComputer | ProviderPlace::Cloud | ProviderPlace::Test => place,
    };
    let read = if again {
        api.read_bill_again(&bytes, &photo.file, cancel)?
    } else {
        api.read_bill_photo(&bytes, &photo.file, cancel)?
    };
    drafted(api, photo, read, place)
}

/// Why the bill is not read without the OCR models: it is a photo, or these pages are pictures and
/// the others alone would pass for the whole bill.
fn needs_models(photo: &Photo, pictures: &[u32]) -> String {
    let file = photo.file.as_str();
    if photo.page_count() == 1 {
        return tf("s112.models.photo", &[("file", file)]);
    }
    let pages: Vec<String> = pictures.iter().map(ToString::to_string).collect();
    let pages = pages.join(", ");
    tf("s112.models.pages", &[("file", file), ("pages", &pages)])
}

/// Sends the photo `consent` was shown for to the cloud provider as `choice`, on the worker.
pub(super) fn send(
    api: &mut Api,
    photo: Photo,
    consent: &CloudBillConsent,
    choice: CloudBillChoice,
    cancel: &CancelToken,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let read = api.send_bill_to_cloud(consent, choice, cancel)?;
    drafted(api, photo, read, ProviderPlace::Cloud)
}

/// What a read gave, with the engine's check of a draft.
fn drafted(
    api: &mut Api,
    photo: Photo,
    read: BillRead,
    place: ProviderPlace,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let file = photo.file.clone();
    let (id, proposal, rejected) = match read {
        BillRead::Drafted {
            id,
            proposal,
            rejected,
        } => (id, proposal, rejected),
        BillRead::Refused(gate) => return Ok(ReadDone::Refused(gate)),
        BillRead::Failed(reason) => return Ok(ReadDone::Failed(file, reason)),
        BillRead::Cancelled => return Ok(ReadDone::Cancelled),
        BillRead::ReadBefore(earlier) => return Ok(ReadDone::ReadBefore(Box::new(photo), earlier)),
        BillRead::NeedsConsent(consent) => {
            return Ok(ReadDone::NeedsConsent(Box::new(photo), consent));
        }
    };
    let draft = match proposal {
        Proposal::VoucherDraft(d) => d,
        Proposal::MatchSuggestion(_)
        | Proposal::ReportQuery(_)
        | Proposal::MappingSuggestion(_)
        | Proposal::ReconExplanation(_) => {
            return Ok(ReadDone::Failed(
                file,
                lit("the assistant did not draft a voucher"),
            ));
        }
    };
    show_draft(api, photo, (id, draft, rejected), place)
}

/// The draft an earlier read of the same file stored, on the photo just opened.
pub(super) fn reopen(
    api: &mut Api,
    photo: Photo,
    id: EventSeq,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let place = match api.ai_gate(ledgerly_api::AiFeature::BillReading)? {
        AiGate::Ready(info) => info.place,
        AiGate::NotInstalled(_) => ProviderPlace::ThisComputer,
        refused @ (AiGate::NotChosen
        | AiGate::Off
        | AiGate::FeatureOff
        | AiGate::NotConfigured(_)) => return Ok(ReadDone::Refused(refused)),
    };
    match api.ai_draft(id)?.proposal {
        Proposal::VoucherDraft(draft) => show_draft(api, photo, (id, draft, Vec::new()), place),
        Proposal::MatchSuggestion(_)
        | Proposal::ReportQuery(_)
        | Proposal::MappingSuggestion(_)
        | Proposal::ReconExplanation(_) => Ok(ReadDone::Failed(
            photo.file,
            lit("the assistant did not draft a voucher"),
        )),
    }
}

/// The draft with the engine's first check of it.
fn show_draft(
    api: &mut Api,
    photo: Photo,
    (id, draft, rejected): (EventSeq, Box<VoucherDraft>, Vec<RejectedField>),
    place: ProviderPlace,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let edits = DraftEdits::default();
    let checked = check(api, &draft, &edits)?;
    let photo = photo.with_draft(&draft);
    let view = BillView {
        id,
        review: needs_review(&draft),
        rejected,
        edits,
        confidence: lowest_confidence(&draft),
        draft,
        place,
        checked,
    };
    Ok(ReadDone::Drafted(Box::new(photo), Box::new(view)))
}

/// The engine's check of the draft with the person's answers, and the lines as the card shows
/// them.
pub(super) fn check(
    api: &Api,
    draft: &VoucherDraft,
    edits: &DraftEdits,
) -> Result<Checked, ledgerly_api::ApiError> {
    let bill = api.check_bill(draft, edits)?;
    let books = match api.books()? {
        Outcome::Value(books) => Some(books),
        Outcome::Unsupported(_) => None,
    };
    let lists = books.as_ref().map_or_default(Lists::of);
    let name_of = |id: LedgerId| {
        let ledgers = &books.as_ref()?.masters.ledgers;
        ledgers.get(&id).map(|l| l.name.clone())
    };
    let lines = draft
        .lines
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let mut answers = edits.line_ledgers.iter().rev();
            let picked = answers.find(|(i, _)| *i == n).map(|(_, id)| *id);
            let supplier = l.side == DrCr::Cr;
            // The engine makes the tax lines of a company with GST from its tax ledgers.
            let head = lists.gst
                && books
                    .as_ref()
                    .is_some_and(|b| printed_head(l, &b.masters).is_some());
            BillLine {
                side: l.side,
                ledger: edits
                    .bill
                    .party
                    .filter(|_| supplier)
                    .or(picked)
                    .or(l.ledger)
                    .and_then(name_of),
                read: l.ledger_name.value.clone(),
                amount: l.amount.value,
                open: l.ledger.is_none() && !supplier && !head,
                head,
            }
        })
        .collect();
    let bill_date = edits.date.or(draft.date.as_ref().map(|d| d.value));
    let (engine_total, verdict, blocked_on, date) = match &bill.outcome {
        Outcome::Value(DraftCheck::Ok(voucher)) => {
            // The value of the bill: what the supplier is owed, before any tax deducted.
            let owed = voucher
                .ledger_lines
                .iter()
                .find(|l| Some(l.ledger) == voucher.party && l.amount.side == DrCr::Cr)
                .map(|l| l.amount.amount);
            let total = bill.engine.map(|e| e.total).or(owed);
            (total, Ok(()), None, Some(voucher.date))
        }
        Outcome::Value(DraftCheck::Blocked { field, reason }) => (
            bill.engine.map(|e| e.total),
            Err(reason.clone()),
            Some(field.clone()),
            bill_date,
        ),
        Outcome::Unsupported(u) => (None, Err(unsupported_text(u)), None, bill_date),
    };
    Ok(Checked {
        lines,
        engine_total,
        verdict,
        blocked_on,
        bill,
        lists,
        dates: (date, api.lock_date()),
    })
}

/// The reader's lowest confidence over the draft's amounts and ledger names, per mille.
fn lowest_confidence(draft: &VoucherDraft) -> u16 {
    draft
        .lines
        .iter()
        .map(|l| {
            l.amount
                .confidence_permille
                .min(l.ledger_name.confidence_permille)
        })
        .min()
        .unwrap_or(0)
}
