//! Deterministic work budget (specs/adr/0008-deterministic-work-budget.md).
//! One unit is one step of a phase's inner loop.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfFuel;

#[derive(Clone, Debug)]
pub struct Fuel {
    limit: u64,
    used: u64,
    /// Units held back for mandatory phases; optional passes may not dip into them.
    reserve: u64,
    /// Whether optional work has been refused or skipped for lack of fuel.
    short: bool,
    /// Units a scan would have cost beyond what was charged ([`Fuel::burn_discounted`]).
    saved: u64,
    /// Whether the limit applies to the undiscounted units.
    list_price: bool,
}

impl Fuel {
    pub fn new(limit: u64) -> Self {
        Fuel {
            limit,
            used: 0,
            reserve: 0,
            short: false,
            saved: 0,
            list_price: false,
        }
    }

    /// A counter whose limit ignores discounts, so a cap taken from
    /// [`Fuel::list_used`] stops the work where the same cap on scan charges would.
    pub fn at_list_price(limit: u64) -> Self {
        Fuel {
            list_price: true,
            ..Fuel::new(limit)
        }
    }

    /// Units used had no charge been discounted.
    pub fn list_used(&self) -> u64 {
        self.used.saturating_add(self.saved)
    }

    /// What the limit is compared with.
    fn counted(&self) -> u64 {
        if self.list_price {
            self.list_used()
        } else {
            self.used
        }
    }

    /// Optional work costing `charge` units where a plain scan costs `list`; never
    /// charges more than `list`.
    pub fn burn_discounted(&mut self, charge: u64, list: u64) -> Result<(), OutOfFuel> {
        let charge = charge.min(list);
        if self.list_price && self.counted().saturating_add(list) > self.limit {
            self.short = true;
            return Err(OutOfFuel);
        }
        self.burn_optional(charge)?;
        self.saved = self.saved.saturating_add(list - charge);
        Ok(())
    }

    pub fn used(&self) -> u64 {
        self.used
    }

    pub fn remaining(&self) -> u64 {
        self.limit.saturating_sub(self.used)
    }

    /// Whether any optional work was left out for lack of fuel (`I036`).
    pub fn ran_short(&self) -> bool {
        self.short
    }

    /// Records optional work skipped without a [`Fuel::burn_optional`] call.
    pub fn mark_short(&mut self) {
        self.short = true;
    }

    pub fn set_reserve(&mut self, units: u64) {
        self.reserve = units;
    }

    /// Mandatory work: may consume the reserve. Exhaustion means `TooLarge`.
    pub fn burn(&mut self, units: u64) -> Result<(), OutOfFuel> {
        let next = self.used.saturating_add(units);
        if self.counted().saturating_add(units) > self.limit {
            self.used = self.limit;
            return Err(OutOfFuel);
        }
        self.used = next;
        Ok(())
    }

    /// Optional work: fails (without consuming) once only the reserve is left.
    pub fn burn_optional(&mut self, units: u64) -> Result<(), OutOfFuel> {
        let next = self.used.saturating_add(units);
        if self.counted().saturating_add(units) > self.limit.saturating_sub(self.reserve) {
            self.short = true;
            return Err(OutOfFuel);
        }
        self.used = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mandatory_burn_fails_past_limit() {
        let mut f = Fuel::new(10);
        assert!(f.burn(10).is_ok());
        assert_eq!(f.burn(1), Err(OutOfFuel));
    }

    #[test]
    fn a_list_price_cap_ignores_the_discount() {
        let mut main = Fuel::new(100);
        assert!(main.burn_discounted(5, 50).is_ok());
        assert_eq!((main.used(), main.list_used()), (5, 50));
        // A discount never raises a charge.
        assert!(main.burn_discounted(30, 10).is_ok());
        assert_eq!(main.used(), 15);

        let mut capped = Fuel::at_list_price(60);
        assert!(capped.burn_discounted(5, 50).is_ok());
        assert_eq!(capped.burn_discounted(1, 11), Err(OutOfFuel));
        assert_eq!(capped.burn(11), Err(OutOfFuel));
        assert!(capped.ran_short());
    }

    #[test]
    fn optional_burn_respects_reserve() {
        let mut f = Fuel::new(10);
        f.set_reserve(4);
        assert!(f.burn_optional(6).is_ok());
        assert_eq!(f.burn_optional(1), Err(OutOfFuel));
        assert_eq!(f.used(), 6);
        assert!(f.burn(4).is_ok());
    }
}
