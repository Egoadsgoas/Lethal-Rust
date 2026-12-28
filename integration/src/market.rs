//! Exact stock Terminal.SetItemSales math, excluding game-clock/seed
//! acquisition and rendering. Mono's seeded System.Random here is only
//! the original non-security gameplay random sequence.
use crate::{arr, num, txt, Game, F};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceMonthDay {
    pub month: u8,
    pub day: u8,
}
impl SourceMonthDay {
    fn stock_bonus(self) -> F<bool> {
        if !(1..=12).contains(&self.month) || !(1..=31).contains(&self.day) {
            return Err("unobserved or invalid original Terminal calendar date".into());
        }
        Ok(self.month == 10 && self.day == 23)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaleRefresh {
    pub slots: Vec<i32>,
    pub holiday: bool,
    pub positive_draws: usize,
    /// Order of written indices, including re-writes allowed by actual source.
    pub modified_indices: Vec<usize>,
}
pub struct SaleCatalogue {
    source_terminal_id: String,
    source_store_slots: Vec<String>,
    highest_item_sales: Vec<i32>,
    vehicles: usize,
}
impl SaleCatalogue {
    /// highestSalePercentage comes from each original Item ordered by the true
    /// Terminal.buyableItemsList, not a balance guess or public wiki.
    pub fn from_extracted(game: &Game, path: impl AsRef<Path>) -> F<Self> {
        let v: Value = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if v["schema"] != 1 || txt(&v, "source_terminal")? != game.terminal_id {
            return Err("foreign original terminal sale catalogue".into());
        }
        let vehicles = usize::try_from(num(&v, "source_vehicle_count")?)
            .map_err(|_| "invalid vehicle count")?;
        if Some(vehicles) != game.source_vehicle_count {
            return Err("unmatched original sale vehicle order".into());
        }
        let fields = arr(&v, "items")?;
        if fields.len() != game.store.len() {
            return Err("unmatched original Item sale list".into());
        }
        let mut highest_item_sales = Vec::new();
        for (row, id) in fields.iter().zip(&game.store) {
            if txt(row, "source_item_ref")? != id {
                return Err("unmatched original Item PPtr for sale slot".into());
            }
            highest_item_sales.push(num(row, "highestSalePercentage")?);
        }
        Ok(Self {
            source_terminal_id: game.terminal_id.clone(),
            source_store_slots: game.store.clone(),
            highest_item_sales,
            vehicles,
        })
    }
    pub fn matches_game(&self, game: &Game) -> bool {
        self.source_terminal_id == game.terminal_id
            && self.source_store_slots == game.store
            && Some(self.vehicles) == game.source_vehicle_count
    }
    pub fn day_change(
        &self,
        native_map_seed: i32,
        original_date: SourceMonthDay,
        previous_sales: &[i32],
    ) -> F<SaleRefresh> {
        stock_day_change(
            native_map_seed,
            original_date,
            &self.highest_item_sales,
            self.vehicles,
            previous_sales,
        )
    }
}

fn stock_day_change(
    native_map_seed: i32,
    original_date: SourceMonthDay,
    maximum_item_sale: &[i32],
    vehicles: usize,
    previous_sales: &[i32],
) -> F<SaleRefresh> {
    let count = maximum_item_sale
        .len()
        .checked_add(vehicles)
        .filter(|n| (1..=256).contains(n))
        .ok_or("unsupported original Sale table count")?;
    let holiday = original_date.stock_bonus()?;
    let mut random = StockShopRandom::new(native_map_seed.wrapping_add(90));
    let samples = if holiday {
        random.next(-2, 9)
    } else {
        random.next(-10, 5)
    }
    .max(0) as usize;
    if !previous_sales.is_empty()
        && (previous_sales.len() != count
            || previous_sales
                .iter()
                .any(|n| !(10..=100).contains(n) || n % 10 != 0))
    {
        return Err("prior original shop price snapshot doesn't match source list".into());
    }
    let mut slots = if samples > 0 || previous_sales.is_empty() {
        vec![100; count]
    } else {
        previous_sales.to_vec()
    };
    let mut modified_indices = Vec::new();
    for remaining in (count.saturating_sub(samples)..count).rev().map(|n| n + 1) {
        let selected = random.next(0, remaining as i32) as usize;
        let highest = maximum_item_sale
            .get(selected)
            .map(|&x| x.clamp(0, 90))
            .unwrap_or(80);
        let price = 100 - random.next(0, highest);
        // Original writes [selected] and removes *at* selected. The list
        // values don't matter, only its current count visibly does.
        slots[selected] = nearest_ten_to_even(price);
        modified_indices.push(selected);
    }
    Ok(SaleRefresh {
        slots,
        holiday,
        positive_draws: samples,
        modified_indices,
    })
}

fn nearest_ten_to_even(x: i32) -> i32 {
    let q = x / 10;
    let r = x % 10;
    (q + i32::from(r > 5 || (r == 5 && q % 2 == 1))) * 10
}

struct StockShopRandom {
    numbers: [i32; 56],
    index: usize,
    adj: usize,
}
impl StockShopRandom {
    // Same explicitly seeded compatibility sequence established for the
    // installed Mono game in dungeon-port::ExplicitLevelRandom.
    fn new(seed: i32) -> Self {
        let mut numbers = [0; 56];
        let mut mj = 161_803_398 - seed.checked_abs().unwrap_or(i32::MAX);
        numbers[55] = mj;
        let mut mk = 1i32;
        let mut index = 0;
        for _ in 1..55 {
            index = (index + 21) % 55;
            numbers[index] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(i32::MAX);
            }
            mj = numbers[index];
        }
        for _ in 1..5 {
            for i in 1..56 {
                numbers[i] = numbers[i].wrapping_sub(numbers[1 + (i + 30) % 55]);
                if numbers[i] < 0 {
                    numbers[i] = numbers[i].wrapping_add(i32::MAX);
                }
            }
        }
        Self {
            numbers,
            index: 0,
            adj: 21,
        }
    }
    fn next(&mut self, min: i32, max: i32) -> i32 {
        self.index = if self.index == 55 { 1 } else { self.index + 1 };
        self.adj = if self.adj == 55 { 1 } else { self.adj + 1 };
        let mut item = self.numbers[self.index].wrapping_sub(self.numbers[self.adj]);
        if item == i32::MAX {
            item -= 1;
        }
        if item < 0 {
            item = item.wrapping_add(i32::MAX);
        }
        self.numbers[self.index] = item;
        let sample = item as f64 * 4.656_612_875_245_797e-10;
        ((max - min) as f64 * sample) as i32 + min
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn banks(n: usize) -> Vec<i32> {
        (0..n).map(|i| (i as i32) * 23 % 114 - 9).collect()
    }
    #[test]
    fn stock_early_return_preserves_old_table_and_empty_means_initialize() {
        let date = SourceMonthDay { month: 12, day: 21 };
        let limits = vec![80, 50, 0];
        let old = [50, 70, 80, 100];
        let mut matched = false;
        for seed in -100..=100 {
            let b = stock_day_change(seed, date, &limits, 1, &old).unwrap();
            if b.positive_draws == 0 {
                assert_eq!(b.slots, old);
                let initial = stock_day_change(seed, date, &limits, 1, &[]).unwrap();
                assert_eq!(initial.slots, [100, 100, 100, 100]);
                matched = true;
            }
        }
        assert!(matched);
        assert!(stock_day_change(0, date, &limits, 1, &[100]).is_err());
    }
    #[test]
    #[ignore = "run Verify-Market.ps1 to generate the independent C# vectors"]
    fn differential_original_post_day_sale_vectors() {
        let file = std::env::var("LRE_MARKET_VECTORS").expect("independent C# output");
        let s = std::fs::read_to_string(file).unwrap();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let game = Game::load(&assets.join("original-gameplay-serialized.json")).unwrap();
        let stock =
            SaleCatalogue::from_extracted(&game, assets.join("original-terminal-sale-fields.json"))
                .unwrap();
        let mut actual_lists = 0;
        let mut cases = 0;
        let mut repeated_slot = 0;
        let mut prior_kept = 0;
        for row in s.lines() {
            let columns = row.split('|').collect::<Vec<_>>();
            assert_eq!(columns.len(), 9);
            let seed = columns[0].parse::<i32>().unwrap();
            let date = SourceMonthDay {
                month: columns[1].parse().unwrap(),
                day: columns[2].parse().unwrap(),
            };
            let items = columns[3].parse().unwrap();
            let vehicles = columns[4].parse().unwrap();
            let list = |text: &str| {
                text.split(',')
                    .filter(|x| !x.is_empty())
                    .map(|x| x.parse::<i32>().unwrap())
                    .collect::<Vec<_>>()
            };
            let previous = list(columns[5]);
            let got = if items == 15 && vehicles == 1 {
                actual_lists += 1;
                stock.day_change(seed, date, &previous).unwrap()
            } else {
                stock_day_change(seed, date, &banks(items), vehicles, &previous).unwrap()
            };
            let expected_slots = list(columns[7]);
            let expected_mods = list(columns[8])
                .into_iter()
                .map(|x| x as usize)
                .collect::<Vec<_>>();
            assert_eq!(
                got.positive_draws,
                columns[6].parse::<usize>().unwrap(),
                "seed {seed} {date:?}"
            );
            assert_eq!(got.slots, expected_slots, "seed {seed} {date:?}");
            assert_eq!(got.modified_indices, expected_mods, "seed {seed} {date:?}");
            let unique = got
                .modified_indices
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            repeated_slot += usize::from(unique.len() != got.modified_indices.len());
            prior_kept += usize::from(got.positive_draws == 0 && !columns[5].is_empty());
            cases += 1;
        }
        assert!(cases >= 4_000 && actual_lists >= 1_000 && repeated_slot > 0 && prior_kept > 0);
        println!("{cases} original SetItemSales C# cases ({actual_lists} real stock lists); {repeated_slot} repeated writes; {prior_kept} previous tables kept.");
    }
}
