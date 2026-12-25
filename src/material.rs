#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Material {
    #[default]
    Empty,
    Stone,
    Sand,
    Water,
    Oil,
    Wood,
    Fire,
    Smoke,
    Steam,
    Lava,
    Plant,
}

impl Material {
    pub const COUNT: usize = 11;
    pub const ALL: [Material; Self::COUNT] = [
        Material::Empty,
        Material::Stone,
        Material::Sand,
        Material::Water,
        Material::Oil,
        Material::Wood,
        Material::Fire,
        Material::Smoke,
        Material::Steam,
        Material::Lava,
        Material::Plant,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Material::Empty => "empty",
            Material::Stone => "stone",
            Material::Sand => "sand",
            Material::Water => "water",
            Material::Oil => "oil",
            Material::Wood => "wood",
            Material::Fire => "fire",
            Material::Smoke => "smoke",
            Material::Steam => "steam",
            Material::Lava => "lava",
            Material::Plant => "plant",
        }
    }

    pub fn is_liquid(self) -> bool {
        matches!(self, Material::Water | Material::Oil | Material::Lava)
    }

    pub fn is_flammable(self) -> bool {
        matches!(self, Material::Oil | Material::Wood | Material::Plant)
    }

    /// How dense a cell is when something tries to sink into it. Nothing moves
    /// into `u8::MAX`.
    pub(crate) fn density(self) -> u8 {
        match self {
            // Gases and flames give way to everything that falls.
            Material::Empty | Material::Fire | Material::Smoke | Material::Steam => 0,
            Material::Oil => 1,
            Material::Water => 2,
            Material::Sand | Material::Lava => 3,
            Material::Stone | Material::Wood | Material::Plant => u8::MAX,
        }
    }

    /// Can `self`, which falls, trade places with `other`?
    pub(crate) fn sinks_into(self, other: Material) -> bool {
        // Lava reacts with water instead of sinking through it.
        self.density() > other.density() && !(self == Material::Lava && other == Material::Water)
    }
}
