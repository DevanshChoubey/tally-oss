//! The heads of the Balance Sheet and the Statement of Profit and Loss in Division I of Schedule
//! III to the Companies Act, 2013 (source in [`crate::schedule3`]), and the user's mapping of the
//! company's groups, ledgers and stock to them.

use std::collections::BTreeMap;

use ledgerly_core::{Date, GroupId, LedgerId, Paise, StockGroupId};
use ledgerly_model::Books;

/// Which of the two statements a head belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Statement {
    /// Part I, the Balance Sheet.
    BalanceSheet,
    /// Part II, the Statement of Profit and Loss.
    ProfitAndLoss,
}

/// A line of the two statements that figures of the books are put under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(
    missing_docs,
    reason = "each variant is the line of the Schedule its label names"
)]
pub enum Head {
    ShareCapital,
    ReservesAndSurplus,
    ShareWarrants,
    ShareApplicationMoney,
    LongTermBorrowings,
    DeferredTaxLiabilities,
    OtherLongTermLiabilities,
    LongTermProvisions,
    ShortTermBorrowings,
    /// Trade payables, to (A) or (B) by the enterprise class recorded for each supplier.
    TradePayablesByClass,
    TradePayablesMse,
    TradePayablesOthers,
    OtherCurrentLiabilities,
    ShortTermProvisions,
    PropertyPlantEquipment,
    IntangibleAssets,
    CapitalWorkInProgress,
    IntangiblesUnderDevelopment,
    NonCurrentInvestments,
    DeferredTaxAssets,
    LongTermLoansAndAdvances,
    OtherNonCurrentAssets,
    CurrentInvestments,
    Inventories,
    TradeReceivables,
    CashAndCashEquivalents,
    ShortTermLoansAndAdvances,
    OtherCurrentAssets,
    RevenueFromOperations,
    OtherIncome,
    CostOfMaterialsConsumed,
    PurchasesOfStockInTrade,
    ChangesInInventories,
    EmployeeBenefits,
    FinanceCosts,
    DepreciationAndAmortisation,
    OtherExpenses,
    ExceptionalItems,
    ExtraordinaryItems,
    CurrentTax,
    DeferredTax,
    DiscontinuingOperations,
    TaxOfDiscontinuingOperations,
}

impl Head {
    /// Every head, in the order of the Schedule.
    pub const ALL: [Head; 43] = [
        Head::ShareCapital,
        Head::ReservesAndSurplus,
        Head::ShareWarrants,
        Head::ShareApplicationMoney,
        Head::LongTermBorrowings,
        Head::DeferredTaxLiabilities,
        Head::OtherLongTermLiabilities,
        Head::LongTermProvisions,
        Head::ShortTermBorrowings,
        Head::TradePayablesByClass,
        Head::TradePayablesMse,
        Head::TradePayablesOthers,
        Head::OtherCurrentLiabilities,
        Head::ShortTermProvisions,
        Head::PropertyPlantEquipment,
        Head::IntangibleAssets,
        Head::CapitalWorkInProgress,
        Head::IntangiblesUnderDevelopment,
        Head::NonCurrentInvestments,
        Head::DeferredTaxAssets,
        Head::LongTermLoansAndAdvances,
        Head::OtherNonCurrentAssets,
        Head::CurrentInvestments,
        Head::Inventories,
        Head::TradeReceivables,
        Head::CashAndCashEquivalents,
        Head::ShortTermLoansAndAdvances,
        Head::OtherCurrentAssets,
        Head::RevenueFromOperations,
        Head::OtherIncome,
        Head::CostOfMaterialsConsumed,
        Head::PurchasesOfStockInTrade,
        Head::ChangesInInventories,
        Head::EmployeeBenefits,
        Head::FinanceCosts,
        Head::DepreciationAndAmortisation,
        Head::OtherExpenses,
        Head::ExceptionalItems,
        Head::ExtraordinaryItems,
        Head::CurrentTax,
        Head::DeferredTax,
        Head::DiscontinuingOperations,
        Head::TaxOfDiscontinuingOperations,
    ];

    /// The heads the opening and closing stock may be put under in the Statement of Profit and
    /// Loss: raw materials are consumed, finished goods, work-in-progress and stock-in-trade
    /// change, and stores and spares are among the other expenses (Part II, instruction 5
    /// (vi)(a), lists their consumption as an expenditure of its own).
    pub const OF_STOCK: [Head; 3] = [
        Head::CostOfMaterialsConsumed,
        Head::ChangesInInventories,
        Head::OtherExpenses,
    ];

    /// The word the head is stored under and the command line takes.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Head::ShareCapital => "share-capital",
            Head::ReservesAndSurplus => "reserves-and-surplus",
            Head::ShareWarrants => "share-warrants",
            Head::ShareApplicationMoney => "share-application-money",
            Head::LongTermBorrowings => "long-term-borrowings",
            Head::DeferredTaxLiabilities => "deferred-tax-liabilities",
            Head::OtherLongTermLiabilities => "other-long-term-liabilities",
            Head::LongTermProvisions => "long-term-provisions",
            Head::ShortTermBorrowings => "short-term-borrowings",
            Head::TradePayablesByClass => "trade-payables-by-class",
            Head::TradePayablesMse => "trade-payables-micro-small",
            Head::TradePayablesOthers => "trade-payables-others",
            Head::OtherCurrentLiabilities => "other-current-liabilities",
            Head::ShortTermProvisions => "short-term-provisions",
            Head::PropertyPlantEquipment => "property-plant-equipment",
            Head::IntangibleAssets => "intangible-assets",
            Head::CapitalWorkInProgress => "capital-work-in-progress",
            Head::IntangiblesUnderDevelopment => "intangibles-under-development",
            Head::NonCurrentInvestments => "non-current-investments",
            Head::DeferredTaxAssets => "deferred-tax-assets",
            Head::LongTermLoansAndAdvances => "long-term-loans-and-advances",
            Head::OtherNonCurrentAssets => "other-non-current-assets",
            Head::CurrentInvestments => "current-investments",
            Head::Inventories => "inventories",
            Head::TradeReceivables => "trade-receivables",
            Head::CashAndCashEquivalents => "cash-and-cash-equivalents",
            Head::ShortTermLoansAndAdvances => "short-term-loans-and-advances",
            Head::OtherCurrentAssets => "other-current-assets",
            Head::RevenueFromOperations => "revenue-from-operations",
            Head::OtherIncome => "other-income",
            Head::CostOfMaterialsConsumed => "cost-of-materials-consumed",
            Head::PurchasesOfStockInTrade => "purchases-of-stock-in-trade",
            Head::ChangesInInventories => "changes-in-inventories",
            Head::EmployeeBenefits => "employee-benefits-expense",
            Head::FinanceCosts => "finance-costs",
            Head::DepreciationAndAmortisation => "depreciation-and-amortisation",
            Head::OtherExpenses => "other-expenses",
            Head::ExceptionalItems => "exceptional-items",
            Head::ExtraordinaryItems => "extraordinary-items",
            Head::CurrentTax => "current-tax",
            Head::DeferredTax => "deferred-tax",
            Head::DiscontinuingOperations => "discontinuing-operations",
            Head::TaxOfDiscontinuingOperations => "tax-of-discontinuing-operations",
        }
    }

    /// The head stored as `code`; `None` for a word that is none.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Head> {
        Head::ALL.into_iter().find(|h| h.code() == code)
    }

    /// The line's words in the Schedule.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Head::ShareCapital => "Share capital",
            Head::ReservesAndSurplus => "Reserves and surplus",
            Head::ShareWarrants => "Money received against share warrants",
            Head::ShareApplicationMoney => "Share application money pending allotment",
            Head::LongTermBorrowings => "Long-term borrowings",
            Head::DeferredTaxLiabilities => "Deferred tax liabilities (Net)",
            Head::OtherLongTermLiabilities => "Other Long-term liabilities",
            Head::LongTermProvisions => "Long-term provisions",
            Head::ShortTermBorrowings => "Short-term borrowings",
            Head::TradePayablesByClass => "Trade payables (by each supplier's MSME entry)",
            Head::TradePayablesMse => {
                "total outstanding dues of micro enterprises and small enterprises"
            }
            Head::TradePayablesOthers => {
                "total outstanding dues of creditors other than micro enterprises and small enterprises"
            }
            Head::OtherCurrentLiabilities => "Other current liabilities",
            Head::ShortTermProvisions => "Short-term provisions",
            Head::PropertyPlantEquipment => "Property, Plant and Equipment",
            Head::IntangibleAssets => "Intangible assets",
            Head::CapitalWorkInProgress => "Capital work-in-progress",
            Head::IntangiblesUnderDevelopment => "Intangible assets under development",
            Head::NonCurrentInvestments => "Non-current investments",
            Head::DeferredTaxAssets => "Deferred tax assets (net)",
            Head::LongTermLoansAndAdvances => "Long-term loans and advances",
            Head::OtherNonCurrentAssets => "Other non-current assets",
            Head::CurrentInvestments => "Current investments",
            Head::Inventories => "Inventories",
            Head::TradeReceivables => "Trade receivables",
            Head::CashAndCashEquivalents => "Cash and cash equivalents",
            Head::ShortTermLoansAndAdvances => "Short-term loans and advances",
            Head::OtherCurrentAssets => "Other current assets",
            Head::RevenueFromOperations => "Revenue from operations",
            Head::OtherIncome => "Other income",
            Head::CostOfMaterialsConsumed => "Cost of materials consumed",
            Head::PurchasesOfStockInTrade => "Purchases of Stock-in-Trade",
            Head::ChangesInInventories => {
                "Changes in inventories of finished goods, work-in-progress and Stock-in-Trade"
            }
            Head::EmployeeBenefits => "Employee benefits expense",
            Head::FinanceCosts => "Finance costs",
            Head::DepreciationAndAmortisation => "Depreciation and amortisation expense",
            Head::OtherExpenses => "Other expenses",
            Head::ExceptionalItems => "Exceptional items",
            Head::ExtraordinaryItems => "Extraordinary items",
            Head::CurrentTax => "Current tax",
            Head::DeferredTax => "Deferred tax",
            Head::DiscontinuingOperations => "Profit/(loss) from discontinuing operations",
            Head::TaxOfDiscontinuingOperations => "Tax expense of discontinuing operations",
        }
    }

    /// The statement the head is a line of.
    #[must_use]
    pub fn statement(self) -> Statement {
        if self < Head::RevenueFromOperations {
            Statement::BalanceSheet
        } else {
            Statement::ProfitAndLoss
        }
    }

    /// Whether the line is stated as a debit: the assets, and the expenses and items the
    /// Schedule deducts.
    #[must_use]
    pub fn is_debit(self) -> bool {
        match self.statement() {
            Statement::BalanceSheet => self >= Head::PropertyPlantEquipment,
            Statement::ProfitAndLoss => !matches!(
                self,
                Head::RevenueFromOperations | Head::OtherIncome | Head::DiscontinuingOperations
            ),
        }
    }
}

/// What a head is chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// A group: every ledger in it, or in a group under it, that has no nearer choice.
    Group(GroupId),
    /// One ledger, whatever its group says.
    Ledger(LedgerId),
    /// A stock group, and the groups under it: its opening and closing stock in the Statement of
    /// Profit and Loss.
    StockGroup(StockGroupId),
    /// The stock no stock group's choice covers, and stock kept on ledgers.
    AllStock,
}

/// The part of a ledger's balance on one date that stands under another head, such as the part of
/// a term loan due within twelve months of the balance sheet date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// The head it stands under.
    pub head: Head,
    /// How much of the balance, on the balance's own side; nil says there is no such part.
    pub amount: Paise,
}

/// The user's choices. What is not in it is unmapped: there is no default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mapping {
    /// The head of each target chosen for.
    pub heads: BTreeMap<Target, Head>,
    /// The parts of balances under another head, by ledger and balance sheet date.
    pub parts: BTreeMap<(LedgerId, Date), Part>,
}

impl Mapping {
    /// The head of `ledger`: its own, or that of the nearest group above it that has one.
    #[must_use]
    pub fn of_ledger(&self, books: &Books, ledger: LedgerId) -> Option<Head> {
        if let Some(head) = self.heads.get(&Target::Ledger(ledger)) {
            return Some(*head);
        }
        self.of_group(books, books.masters.ledgers.get(&ledger)?.group?)
    }

    /// The head of `group`: its own, or that of the nearest group above it that has one.
    #[must_use]
    pub fn of_group(&self, books: &Books, group: GroupId) -> Option<Head> {
        let mut at = Some(group);
        // The hop bound stops a cyclic chart, which the statements themselves report.
        for _ in 0..=books.masters.groups.len() {
            let id = at?;
            if let Some(head) = self.heads.get(&Target::Group(id)) {
                return Some(*head);
            }
            at = books.masters.groups.get(&id)?.parent;
        }
        None
    }

    /// The head of the stock of `group`: its own, that of the nearest stock group above it that
    /// has one, or the choice for all stock. `None` for the group is stock in no group.
    #[must_use]
    pub fn of_stock(&self, books: &Books, group: Option<StockGroupId>) -> Option<Head> {
        let mut at = group;
        for _ in 0..=books.masters.stock_groups.len() {
            let Some(id) = at else { break };
            if let Some(head) = self.heads.get(&Target::StockGroup(id)) {
                return Some(*head);
            }
            at = books.masters.stock_groups.get(&id).and_then(|g| g.parent);
        }
        self.heads.get(&Target::AllStock).copied()
    }
}

/// Why `head` cannot be chosen for `target`, or `None` when it can: a balance goes to the Balance
/// Sheet, an income or expense to the Statement of Profit and Loss, and stock to
/// [`Head::OF_STOCK`].
#[must_use]
pub fn refusal(books: &Books, target: Target, head: Head) -> Option<String> {
    let (name, group) = match target {
        Target::Group(id) => match books.masters.groups.get(&id) {
            Some(g) => (g.name.as_str(), Some(id)),
            None => return Some(format!("there is no group with id {}", id.0)),
        },
        Target::Ledger(id) => match books.masters.ledgers.get(&id) {
            Some(l) => (l.name.as_str(), l.group),
            None => return Some(format!("there is no ledger with id {}", id.0)),
        },
        Target::StockGroup(id) => match books.masters.stock_groups.get(&id) {
            Some(g) => return stock_refusal(&g.name, head),
            None => return Some(format!("there is no stock group with id {}", id.0)),
        },
        Target::AllStock => return stock_refusal("the stock", head),
    };
    let Some(statement) = statement_of(books, group) else {
        return Some(format!(
            "{name} is in no group that is an asset, a liability, an income or an expense; the \
             Profit & Loss A/c stands in Reserves and surplus by the Schedule itself"
        ));
    };
    (statement != head.statement()).then(|| match statement {
        Statement::BalanceSheet => format!(
            "{name} is an asset or a liability, and {} is a line of the Statement of Profit and Loss",
            head.label()
        ),
        Statement::ProfitAndLoss => format!(
            "{name} is an income or an expense, and {} is a line of the Balance Sheet",
            head.label()
        ),
    })
}

fn stock_refusal(name: &str, head: Head) -> Option<String> {
    (!Head::OF_STOCK.contains(&head)).then(|| {
        format!(
            "the opening and closing stock of {name} goes to {}, {} or {}, not to {}",
            Head::CostOfMaterialsConsumed.label(),
            Head::ChangesInInventories.label(),
            Head::OtherExpenses.label(),
            head.label()
        )
    })
}

/// The statement the ledgers of `group` belong to, by the nature of its primary group.
#[must_use]
pub fn statement_of(books: &Books, group: Option<GroupId>) -> Option<Statement> {
    use ledgerly_model::Nature;
    let mut at = group?;
    for _ in 0..=books.masters.groups.len() {
        let g = books.masters.groups.get(&at)?;
        match g.parent {
            Some(parent) => at = parent,
            None => {
                return Some(match g.nature? {
                    Nature::Asset | Nature::Liability => Statement::BalanceSheet,
                    Nature::Income | Nature::Expense => Statement::ProfitAndLoss,
                });
            }
        }
    }
    None
}
