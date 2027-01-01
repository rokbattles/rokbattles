//! Portable RGI-1 forest stored in a Zstandard-compressed JSON bundle.
//! Child links are node indices or the complement of a leaf index.

use std::io::{self, Read};

use serde::Deserialize;

use crate::{VERSION, features::Row};

#[derive(Deserialize)]
struct File {
    version: String,
    tasks: Model,
}

#[derive(Deserialize)]
pub struct Model {
    pub(super) depletion: Task,
    pub(super) reinforcement: Task,
    pub(super) collapse: Task,
}

#[derive(Deserialize)]
pub(super) struct Task {
    features: Vec<String>,
    models: Vec<Forest>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Backend {
    CatBoost,
    LightGbm,
    XgBoost,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Transform {
    Direct,
    Seconds,
    Rate,
    Pressure,
    Binary,
}

#[derive(Deserialize)]
struct Forest {
    backend: Backend,
    weight: f64,
    transform: Transform,
    bias: f64,
    platt: Option<[f64; 2]>,
    levels: Vec<Vec<i64>>,
    sets: Vec<Vec<i64>>,
    feature: Vec<u16>,
    threshold: Vec<f64>,
    cat: Vec<i32>,
    missing_left: Vec<bool>,
    left: Vec<i32>,
    right: Vec<i32>,
    roots: Vec<i32>,
    depths: Vec<usize>,
    leaves: Vec<f64>,
}

impl Model {
    /// Read and validate a compressed model without buffering the entire input file.
    pub fn from_reader(compressed: impl Read) -> io::Result<Self> {
        let decoder = zstd::stream::read::Decoder::new(compressed)?;
        let mut json = Vec::new();
        decoder.take(192 * 1024 * 1024).read_to_end(&mut json)?;
        let file: File = serde_json::from_slice(&json)?;
        let model = file.tasks;
        if file.version != VERSION
            || !model.depletion.valid(74, 3)
            || !model.reinforcement.valid(52, 3)
            || !model.collapse.valid(46, 4)
        {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "incompatible RGI-1 bundle"));
        }
        Ok(model)
    }
}

impl Task {
    fn valid(&self, width: usize, components: usize) -> bool {
        self.features.len() == width
            && self.models.len() == components
            && (self.models.iter().map(|m| m.weight).sum::<f64>() - 1.).abs() < 1e-9
            && self.models.iter().all(|m| m.valid(width))
    }

    pub(super) fn estimate(&self, row: &Row) -> Option<f64> {
        let values: Vec<_> = self
            .features
            .iter()
            .map(|key| row.values.get(key.as_str()).copied())
            .collect::<Option<_>>()?;
        let mut total = 0.;
        for model in &self.models {
            let raw = model.raw(&values)?;
            let estimate = match model.transform {
                Transform::Binary => {
                    let [slope, intercept] = model.platt?;
                    1. / (1. + (-(slope * raw + intercept)).exp())
                }
                Transform::Direct => (raw * 150_000.).max(-*row.values.get("start")?),
                Transform::Seconds => (raw
                    * f64::from(100_000.0_f32 * (row.duration as f32).sqrt()))
                .max(-*row.values.get("start")?),
                Transform::Rate => (raw * 2_000_000.).max(0.),
                Transform::Pressure => {
                    let pressure = *row.values.get("pressure")? as f32;
                    (raw * f64::from(2_000_000.0_f32 * (1.0_f32 + pressure / 4.).sqrt())).max(0.)
                }
            };
            total += model.weight * estimate;
        }
        total.is_finite().then_some(total)
    }
}

impl Forest {
    fn valid(&self, width: usize) -> bool {
        let n = self.feature.len();
        if self.cat.len() != n
            || self.threshold.len() != n
            || self.weight <= 0.
            || self.feature.iter().any(|&f| usize::from(f) >= width)
            || self
                .cat
                .iter()
                .any(|&c| c != -1 && usize::try_from(c).map_or(true, |v| v >= self.sets.len()))
            || self.sets.iter().chain(&self.levels).any(|s| !s.is_sorted())
            || self.platt.is_some() != matches!(self.transform, Transform::Binary)
        {
            return false;
        }
        if self.backend == Backend::CatBoost {
            return !self.depths.is_empty()
                && self.depths.iter().all(|&d| d <= 16)
                && self.depths.iter().sum::<usize>() == n
                && self.depths.iter().map(|d| 1_usize << d).sum::<usize>() == self.leaves.len();
        }
        !self.roots.is_empty()
            && self.left.len() == n
            && self.right.len() == n
            && self.missing_left.len() == n
            && self.levels.len() == width
            && self.roots.iter().chain(&self.left).chain(&self.right).all(|&link| {
                if link < 0 {
                    usize::try_from(!link).is_ok_and(|v| v < self.leaves.len())
                } else {
                    usize::try_from(link).is_ok_and(|v| v < n)
                }
            })
    }

    fn raw(&self, values: &[f64]) -> Option<f64> {
        if self.backend == Backend::CatBoost {
            return self.symmetric(values);
        }
        let mut sum = self.bias;
        for &root in &self.roots {
            let mut link = root;
            // The exported models are at most ten levels deep. Bound malformed cycles too.
            for _ in 0..32 {
                if link < 0 {
                    break;
                }
                let i = usize::try_from(link).ok()?;
                let col = usize::from(*self.feature.get(i)?);
                let value = *values.get(col)?;
                let left = if value.is_nan() {
                    *self.missing_left.get(i)?
                } else if let Ok(set) = usize::try_from(*self.cat.get(i)?) {
                    let id = value as i64;
                    if self.levels.get(col)?.binary_search(&id).is_err() {
                        *self.missing_left.get(i)?
                    } else {
                        self.sets.get(set)?.binary_search(&id).is_ok()
                    }
                } else {
                    let x = f64::from(value as f32);
                    let threshold = *self.threshold.get(i)?;
                    if self.backend == Backend::XgBoost { x < threshold } else { x <= threshold }
                };
                link = *(if left { &self.left } else { &self.right }).get(i)?;
            }
            let leaf = *self.leaves.get(usize::try_from(!link).ok()?)?;
            sum = if self.backend == Backend::XgBoost {
                f64::from(sum as f32 + leaf as f32)
            } else {
                sum + leaf
            };
        }
        Some(sum)
    }

    fn symmetric(&self, values: &[f64]) -> Option<f64> {
        let mut sum = 0.;
        let mut split = 0;
        let mut base = 0;
        for &depth in &self.depths {
            let mut leaf = 0;
            for bit in 0..depth {
                let value = *values.get(usize::from(*self.feature.get(split)?))?;
                let high = if let Ok(set) = usize::try_from(*self.cat.get(split)?) {
                    self.sets.get(set)?.binary_search(&(value as i64)).is_ok()
                } else {
                    f64::from(value as f32) > *self.threshold.get(split)?
                };
                leaf |= usize::from(high) << bit;
                split += 1;
            }
            sum += self.leaves.get(base + leaf)?;
            base += 1 << depth;
        }
        Some(sum + self.bias)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_corrupt_and_incomplete_bundles() {
        assert!(Model::from_reader(b"broken".as_slice()).is_err());
        let incomplete = zstd::encode_all(br#"{"version":"RGI-1","tasks":{}}"#.as_slice(), 1)
            .expect("test bundle");
        assert!(Model::from_reader(incomplete.as_slice()).is_err());
    }
}
