//! Event/parameter model: a named event with ranged parameters whose values drive volume and pitch
//! through piecewise-linear curves, as in an FMOD Designer event (FEV1 layers/parameters, docs/28 section 1.3).
//! The FEV parameter tails are not decoded yet, so definitions are built in code.

#[derive(Clone, Debug, PartialEq)]
pub struct Curve(pub Vec<(f32, f32)>);

impl Curve {
    /// Linear between points, clamped to the end values; points must be sorted by x.
    pub fn eval(&self, x: f32) -> f32 {
        let p = &self.0;
        let (Some(first), Some(last)) = (p.first(), p.last()) else { return 1.0 };
        if x <= first.0 {
            return first.1;
        }
        for w in p.windows(2) {
            if x <= w[1].0 {
                let t = (x - w[0].0) / (w[1].0 - w[0].0).max(1e-9);
                return w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        last.1
    }
}

#[derive(Clone, Debug)]
pub struct ParamDef {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub init: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Volume,
    Pitch,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub param: usize,
    pub target: Target,
    pub curve: Curve,
}

#[derive(Clone, Debug, Default)]
pub struct EventDef {
    pub name: String,
    pub params: Vec<ParamDef>,
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug)]
pub struct EventInstance {
    def: EventDef,
    values: Vec<f32>,
}

impl EventInstance {
    pub fn new(def: EventDef) -> Self {
        let values = def.params.iter().map(|p| p.init).collect();
        EventInstance { def, values }
    }

    /// Clamps to the parameter range; false when the name is unknown.
    pub fn set(&mut self, name: &str, v: f32) -> bool {
        let Some(i) = self.def.params.iter().position(|p| p.name == name) else { return false };
        self.values[i] = v.clamp(self.def.params[i].min, self.def.params[i].max);
        true
    }

    pub fn get(&self, name: &str) -> Option<f32> {
        self.def.params.iter().position(|p| p.name == name).map(|i| self.values[i])
    }

    fn product(&self, t: Target) -> f32 {
        self.def.bindings.iter().filter(|b| b.target == t).map(|b| b.curve.eval(self.values[b.param])).product()
    }

    pub fn volume(&self) -> f32 {
        self.product(Target::Volume)
    }

    pub fn pitch(&self) -> f32 {
        self.product(Target::Pitch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_drive_volume_and_pitch() {
        let def = EventDef {
            name: "engine".into(),
            params: vec![ParamDef { name: "rpm".into(), min: 0.0, max: 8000.0, init: 1000.0 }],
            bindings: vec![
                Binding { param: 0, target: Target::Pitch, curve: Curve(vec![(1000.0, 1.0), (5000.0, 3.0)]) },
                Binding { param: 0, target: Target::Volume, curve: Curve(vec![(0.0, 0.5), (8000.0, 1.0)]) },
            ],
        };
        let mut e = EventInstance::new(def);
        assert_eq!(e.pitch(), 1.0);
        assert!(e.set("rpm", 3000.0) && (e.pitch() - 2.0).abs() < 1e-6);
        assert!(e.set("rpm", 99999.0) && e.get("rpm") == Some(8000.0) && e.volume() == 1.0);
        assert!(!e.set("load", 1.0));
    }
}
