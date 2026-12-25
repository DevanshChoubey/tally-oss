//! The company's cost centre classes (round s111): kept as one JSON list in a `SettingChanged`
//! event under `cost_class.masters`, the last one in force, as the budgets are. What a class does
//! is in [`ledgerly_engine::cost_class`].

use ledgerly_core::Outcome;
use ledgerly_engine::cost_class::{CostClass, fault};
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the classes.
const KEY: &str = "cost_class.masters";

impl Api {
    /// The cost centre classes, by name.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] when the stored list cannot be read; [`ApiError::Store`] when the
    /// journal cannot be.
    pub fn cost_classes(&self) -> Result<Vec<CostClass>, ApiError> {
        let text = self.journal()?.iter().rev().find_map(|r| {
            if let Event::SettingChanged { key, after, .. } = &r.event
                && key == KEY
            {
                Some(after.clone())
            } else {
                None
            }
        });
        match text.filter(|t| !t.is_empty()) {
            None => Ok(Vec::new()),
            Some(text) => serde_json::from_str(&text).map_err(|_| ApiError::BadSetting {
                key: KEY.to_owned(),
                value: text,
            }),
        }
    }

    /// Saves `class` in place of the class named `old`, or as a new one with `None`.
    ///
    /// `Unsupported`, with the reason and nothing stored, when there is no class `old`, another
    /// class has the name (case does not matter), or the class has a [`fault`].
    ///
    /// # Errors
    /// As [`Api::cost_classes`], and [`ApiError::Store`] when the change cannot be committed.
    pub fn set_cost_class(
        &mut self,
        old: Option<&str>,
        class: CostClass,
    ) -> Result<Outcome<()>, ApiError> {
        let class = CostClass {
            name: class.name.trim().to_owned(),
            parts: class.parts,
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut why = fault(&books.masters, &class);
        let mut classes = self.cost_classes()?;
        if let Some(old) = old {
            let before = classes.len();
            classes.retain(|c| c.name != old);
            if classes.len() == before {
                why = why.or_else(|| Some(format!("there is no class named {old}")));
            }
        }
        let same = |c: &CostClass| c.name.to_lowercase() == class.name.to_lowercase();
        if classes.iter().any(same) {
            why = why.or_else(|| Some(format!("there is already a class named {}", class.name)));
        }
        if let Some(why) = why {
            return Ok(Outcome::unsupported("cost centre class", why));
        }
        classes.push(class);
        self.store_cost_classes(classes)?;
        Ok(Outcome::Value(()))
    }

    /// Removes the class named `name`. The vouchers it was used on keep their cost centres.
    ///
    /// # Errors
    /// As [`Api::set_cost_class`].
    pub fn remove_cost_class(&mut self, name: &str) -> Result<Outcome<()>, ApiError> {
        let mut classes = self.cost_classes()?;
        let before = classes.len();
        classes.retain(|c| c.name != name);
        if classes.len() == before {
            return Ok(Outcome::unsupported(
                "cost centre class",
                format!("there is no class named {name}"),
            ));
        }
        self.store_cost_classes(classes)?;
        Ok(Outcome::Value(()))
    }

    fn store_cost_classes(&mut self, mut classes: Vec<CostClass>) -> Result<(), ApiError> {
        classes.sort_by(|a, b| a.name.cmp(&b.name));
        let text = serde_json::to_string(&classes).map_err(|e| ApiError::BadSetting {
            key: KEY.to_owned(),
            value: e.to_string(),
        })?;
        self.change_setting(KEY, &text)
    }
}
