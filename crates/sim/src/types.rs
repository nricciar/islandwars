use serde::{Deserialize, Serialize};

pub const PLAYER_FACTION: FactionId = FactionId(0);
pub const RED_RAIDERS_FACTION: FactionId = FactionId(1);
pub const IRON_SYNDICATE_FACTION: FactionId = FactionId(2);
pub const NEUTRAL_FACTION: FactionId = FactionId(255);

pub const TICK_RATE: f32 = 20.0;
pub const TICK_DT: f32 = 1.0 / TICK_RATE;
pub const TC_TERRITORY_RADIUS: f32 = 22.0;
pub const TC_MIN_SEPARATION: f32 = 38.0;
pub const BASE_POP_CAP: usize = 2;
pub const BAG_POP_BONUS: usize = 2;
pub const MAX_CLAN_POP: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntityId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FactionId(pub u8);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }

    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    #[inline]
    pub fn len_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    #[inline]
    pub fn dist_sq(self, o: Self) -> f32 {
        self.sub(o).len_sq()
    }

    #[inline]
    pub fn dist(self, o: Self) -> f32 {
        self.dist_sq(o).sqrt()
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let l = self.len();
        if l > 1e-5 {
            self.scale(1.0 / l)
        } else {
            Self::ZERO
        }
    }

    #[inline]
    pub fn angle(self) -> f32 {
        self.x.atan2(self.y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceKind {
    Wood,
    Stone,
    Metal,
    Scrap,
}

impl ResourceKind {
    pub fn code(self) -> f32 {
        match self {
            ResourceKind::Wood => 0.0,
            ResourceKind::Stone => 1.0,
            ResourceKind::Metal => 2.0,
            ResourceKind::Scrap => 3.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ResourceKind::Wood => "Wood",
            ResourceKind::Stone => "Stone",
            ResourceKind::Metal => "Metal",
            ResourceKind::Scrap => "Scrap",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceBundle {
    pub wood: u32,
    pub stone: u32,
    pub metal: u32,
    pub scrap: u32,
}

impl ResourceBundle {
    pub const ZERO: Self = Self {
        wood: 0,
        stone: 0,
        metal: 0,
        scrap: 0,
    };

    pub const fn new(wood: u32, stone: u32, metal: u32, scrap: u32) -> Self {
        Self {
            wood,
            stone,
            metal,
            scrap,
        }
    }

    pub fn can_afford(&self, cost: &Self) -> bool {
        self.wood >= cost.wood
            && self.stone >= cost.stone
            && self.metal >= cost.metal
            && self.scrap >= cost.scrap
    }

    pub fn subtract(&mut self, cost: &Self) -> bool {
        if !self.can_afford(cost) {
            return false;
        }
        self.wood -= cost.wood;
        self.stone -= cost.stone;
        self.metal -= cost.metal;
        self.scrap -= cost.scrap;
        true
    }

    pub fn add(&mut self, other: &Self) {
        self.wood = self.wood.saturating_add(other.wood);
        self.stone = self.stone.saturating_add(other.stone);
        self.metal = self.metal.saturating_add(other.metal);
        self.scrap = self.scrap.saturating_add(other.scrap);
    }

    pub fn add_kind(&mut self, kind: ResourceKind, amount: u32) {
        match kind {
            ResourceKind::Wood => self.wood = self.wood.saturating_add(amount),
            ResourceKind::Stone => self.stone = self.stone.saturating_add(amount),
            ResourceKind::Metal => self.metal = self.metal.saturating_add(amount),
            ResourceKind::Scrap => self.scrap = self.scrap.saturating_add(amount),
        }
    }

    pub fn total(&self) -> u32 {
        self.wood + self.stone + self.metal + self.scrap
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn short_label(&self) -> String {
        let mut parts = Vec::new();
        if self.wood > 0 {
            parts.push(format!("{}W", self.wood));
        }
        if self.stone > 0 {
            parts.push(format!("{}S", self.stone));
        }
        if self.metal > 0 {
            parts.push(format!("{}M", self.metal));
        }
        if self.scrap > 0 {
            parts.push(format!("{}Sc", self.scrap));
        }
        parts.join(" ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WeaponKind {
    Rock = 0,
    Bow = 1,
    Revolver = 2,
    SemiAutoRifle = 3,
    AssaultRifle = 4,
}

impl WeaponKind {
    pub fn code(self) -> f32 {
        (self as u8) as f32
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rock => "Rock",
            Self::Bow => "Hunting Bow",
            Self::Revolver => "Revolver",
            Self::SemiAutoRifle => "SAR",
            Self::AssaultRifle => "AK-47",
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::Rock => 10.0,
            Self::Bow => 22.0,
            Self::Revolver => 28.0,
            Self::SemiAutoRifle => 38.0,
            Self::AssaultRifle => 48.0,
        }
    }

    pub fn building_damage(self) -> f32 {
        match self {
            Self::Rock => 6.0,
            Self::Bow => 8.0,
            Self::Revolver => 12.0,
            Self::SemiAutoRifle => 18.0,
            Self::AssaultRifle => 28.0,
        }
    }

    pub fn range(self) -> f32 {
        match self {
            Self::Rock => 2.4,
            Self::Bow => 13.5,
            Self::Revolver => 15.5,
            Self::SemiAutoRifle => 20.5,
            Self::AssaultRifle => 22.0,
        }
    }

    pub fn cooldown_ticks(self) -> u16 {
        match self {
            Self::Rock => 18,
            Self::Bow => 24,
            Self::Revolver => 14,
            Self::SemiAutoRifle => 12,
            Self::AssaultRifle => 8,
        }
    }

    pub fn projectile_speed(self) -> f32 {
        match self {
            Self::Rock => 0.0,
            Self::Bow => 28.0,
            Self::Revolver => 44.0,
            Self::SemiAutoRifle => 54.0,
            Self::AssaultRifle => 60.0,
        }
    }

    pub fn craft_cost(self) -> ResourceBundle {
        match self {
            Self::Rock => ResourceBundle::ZERO,
            Self::Bow => ResourceBundle::new(50, 0, 0, 0),
            Self::Revolver => ResourceBundle::new(40, 0, 50, 25),
            Self::SemiAutoRifle => ResourceBundle::new(0, 0, 120, 65),
            Self::AssaultRifle => ResourceBundle::new(0, 0, 220, 140),
        }
    }

    pub fn required_wb_tier(self) -> u8 {
        match self {
            Self::Rock | Self::Bow => 0,
            Self::Revolver => 1,
            Self::SemiAutoRifle | Self::AssaultRifle => 2,
        }
    }
}

pub const ARMOR_COST: ResourceBundle = ResourceBundle::new(0, 0, 75, 30);
pub const SATCHEL_COST: ResourceBundle = ResourceBundle::new(30, 60, 45, 25);
pub const RECRUIT_COST: ResourceBundle = ResourceBundle::new(80, 40, 0, 0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitRole {
    Idle,
    Gatherer,
    Guard,
    Roamer,
}

impl UnitRole {
    pub fn code(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Gatherer => 1.0,
            Self::Guard => 2.0,
            Self::Roamer => 3.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Gatherer => "Gatherer",
            Self::Guard => "Guard",
            Self::Roamer => "Roamer",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum UnitOrder {
    None,
    MoveTo(Vec2),
    AttackMove(Vec2),
    Gather(EntityId),
    ReturnToTc,
    AttackEntity(EntityId),
    LootBag(EntityId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unit {
    pub id: EntityId,
    pub faction: FactionId,
    pub name: String,
    pub pos: Vec2,
    pub yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub weapon: WeaponKind,
    pub has_armor: bool,
    pub satchels: u8,
    pub role: UnitRole,
    pub preferred_resource: Option<ResourceKind>,
    pub order: UnitOrder,
    pub path: Vec<Vec2>,
    pub carry: ResourceBundle,
    pub carry_cap: u32,
    pub attack_cd: u16,
    pub gather_cd: u16,
    pub repath_cd: u16,
    pub swing_timer: f32,
    pub move_speed: f32,
}

impl Unit {
    pub fn effective_max_hp(&self) -> f32 {
        if self.has_armor { 175.0 } else { 100.0 }
    }
}

/// 5 authentic Rust Base Evolution Stages (stored in `Building::stage` for `BuildingKind::Base`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BaseStage {
    Wood2x1 = 0,
    Stone2x2 = 1,
    ShootingFloor = 2,
    ExternalCompound = 3,
    ArmoredFortress = 4,
}

impl BaseStage {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Wood2x1,
            1 => Self::Stone2x2,
            2 => Self::ShootingFloor,
            3 => Self::ExternalCompound,
            _ => Self::ArmoredFortress,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wood2x1 => "Wood 2x1",
            Self::Stone2x2 => "Stone 2x2 Honeycomb",
            Self::ShootingFloor => "Roof Peaks & Shooting Floor",
            Self::ExternalCompound => "High-External Compound",
            Self::ArmoredFortress => "Armored Zerg Fortress",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Wood2x1 => "Wood 2x1",
            Self::Stone2x2 => "Stone 2x2",
            Self::ShootingFloor => "Roof Peaks",
            Self::ExternalCompound => "Compound",
            Self::ArmoredFortress => "Armored Zerg",
        }
    }

    pub fn max_hp(self) -> f32 {
        match self {
            Self::Wood2x1 => 500.0,
            Self::Stone2x2 => 950.0,
            Self::ShootingFloor => 1550.0,
            Self::ExternalCompound => 2400.0,
            Self::ArmoredFortress => 3600.0,
        }
    }

    pub fn pop_bonus(self) -> usize {
        match self {
            Self::Wood2x1 => 1,
            Self::Stone2x2 => 2,
            Self::ShootingFloor => 3,
            Self::ExternalCompound => 4,
            Self::ArmoredFortress => 6,
        }
    }

    /// Built-in Roof Peak / Compound Peak defense stats: (range, damage, cooldown_ticks)
    pub fn defense_stats(self) -> Option<(f32, f32, u16)> {
        match self {
            Self::Wood2x1 | Self::Stone2x2 => None,
            Self::ShootingFloor => Some((21.0, 16.0, 18)),
            Self::ExternalCompound => Some((24.0, 24.0, 14)),
            Self::ArmoredFortress => Some((27.0, 34.0, 10)),
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Wood2x1 => Some(Self::Stone2x2),
            Self::Stone2x2 => Some(Self::ShootingFloor),
            Self::ShootingFloor => Some(Self::ExternalCompound),
            Self::ExternalCompound => Some(Self::ArmoredFortress),
            Self::ArmoredFortress => None,
        }
    }

    pub fn upgrade_cost_to_next(self) -> Option<ResourceBundle> {
        match self {
            Self::Wood2x1 => Some(ResourceBundle::new(110, 130, 0, 0)),
            Self::Stone2x2 => Some(ResourceBundle::new(0, 180, 75, 20)),
            Self::ShootingFloor => Some(ResourceBundle::new(0, 260, 140, 45)),
            Self::ExternalCompound => Some(ResourceBundle::new(0, 300, 260, 95)),
            Self::ArmoredFortress => None,
        }
    }

    pub fn upkeep_cost(self) -> ResourceBundle {
        match self {
            Self::Wood2x1 => ResourceBundle::new(4, 0, 0, 0),
            Self::Stone2x2 => ResourceBundle::new(0, 6, 0, 0),
            Self::ShootingFloor => ResourceBundle::new(0, 8, 4, 0),
            Self::ExternalCompound => ResourceBundle::new(0, 12, 8, 0),
            Self::ArmoredFortress => ResourceBundle::new(0, 14, 14, 0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildingKind {
    Base = 0,
    WatchTower = 2,
    SleepingBag = 3,
    WorkbenchT1 = 4,
    WorkbenchT2 = 5,
}

impl BuildingKind {
    pub fn code(self) -> f32 {
        (self as u8) as f32
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Base => "Clan Base",
            Self::WatchTower => "Watch Tower",
            Self::SleepingBag => "Sleeping Bag",
            Self::WorkbenchT1 => "Workbench T1",
            Self::WorkbenchT2 => "Workbench T2",
        }
    }

    pub fn cost(self) -> ResourceBundle {
        match self {
            Self::Base => ResourceBundle::new(100, 0, 0, 0),
            Self::WatchTower => ResourceBundle::new(90, 60, 0, 0),
            Self::SleepingBag => ResourceBundle::new(60, 0, 0, 0),
            Self::WorkbenchT1 => ResourceBundle::new(120, 60, 40, 25),
            Self::WorkbenchT2 => ResourceBundle::new(150, 120, 140, 90),
        }
    }

    pub fn base_hp(self) -> f32 {
        match self {
            Self::Base => BaseStage::Wood2x1.max_hp(),
            Self::WatchTower => 380.0,
            Self::SleepingBag => 180.0,
            Self::WorkbenchT1 => 260.0,
            Self::WorkbenchT2 => 360.0,
        }
    }

    pub fn footprint_radius(self) -> f32 {
        match self {
            Self::Base => 3.2,
            Self::WatchTower => 1.9,
            Self::SleepingBag => 1.3,
            Self::WorkbenchT1 => 1.6,
            Self::WorkbenchT2 => 1.8,
        }
    }

    pub fn blocks_enemy_path(self) -> bool {
        matches!(self, Self::Base | Self::WatchTower)
    }

    pub fn can_upgrade(self) -> bool {
        matches!(self, Self::Base | Self::WatchTower)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BuildingTier {
    Wood = 0,
    Stone = 1,
    Metal = 2,
}

impl BuildingTier {
    pub fn code(self) -> f32 {
        (self as u8) as f32
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wood => "Wood",
            Self::Stone => "Stone",
            Self::Metal => "Sheet Metal",
        }
    }

    pub fn hp_multiplier(self) -> f32 {
        match self {
            Self::Wood => 1.0,
            Self::Stone => 2.2,
            Self::Metal => 3.8,
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Wood => Some(Self::Stone),
            Self::Stone => Some(Self::Metal),
            Self::Metal => None,
        }
    }

    pub fn upgrade_cost_to_next(self) -> Option<ResourceBundle> {
        match self {
            Self::Wood => Some(ResourceBundle::new(0, 75, 0, 0)),
            Self::Stone => Some(ResourceBundle::new(0, 0, 90, 15)),
            Self::Metal => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub id: EntityId,
    pub faction: FactionId,
    pub kind: BuildingKind,
    /// For `WatchTower`: Wood(0)/Stone(1)/Metal(2). For `Base`: `BaseStage` (0..=4).
    pub tier: BuildingTier,
    pub base_stage: BaseStage,
    pub pos: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub attack_cd: u16,
    pub decaying: bool,
}

impl Building {
    pub fn stage_or_tier_code(&self) -> f32 {
        if self.kind == BuildingKind::Base {
            (self.base_stage as u8) as f32
        } else {
            self.tier.code()
        }
    }

    pub fn display_tier_label(&self) -> &'static str {
        if self.kind == BuildingKind::Base {
            self.base_stage.label()
        } else {
            self.tier.label()
        }
    }

    pub fn next_upgrade_info(&self) -> Option<(&'static str, ResourceBundle)> {
        if self.kind == BuildingKind::Base {
            let next = self.base_stage.next()?;
            let cost = self.base_stage.upgrade_cost_to_next()?;
            Some((next.short_label(), cost))
        } else if self.kind.can_upgrade() {
            let next = self.tier.next()?;
            let cost = self.tier.upgrade_cost_to_next()?;
            Some((next.label(), cost))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResourceNode {
    pub id: EntityId,
    pub kind: ResourceKind,
    pub pos: Vec2,
    pub amount: u32,
    pub max_amount: u32,
    pub scale: f32,
    pub respawn_ticks: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LootBag {
    pub id: EntityId,
    pub pos: Vec2,
    pub resources: ResourceBundle,
    pub weapon: Option<WeaponKind>,
    pub has_armor: bool,
    pub satchels: u8,
    pub is_airdrop: bool,
    pub ttl_ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectileKind {
    Arrow = 0,
    Bullet = 1,
    TurretBolt = 2,
    Satchel = 3,
}

impl ProjectileKind {
    pub fn code(self) -> f32 {
        (self as u8) as f32
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Projectile {
    pub id: EntityId,
    pub faction: FactionId,
    pub attacker_unit_id: Option<EntityId>,
    pub kind: ProjectileKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub target_pos: Vec2,
    pub target_id: Option<EntityId>,
    pub damage: f32,
    pub building_damage: f32,
    pub splash_radius: f32,
    pub ttl_ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PingKind {
    Gunshot = 0,
    Explosion = 1,
    Airdrop = 2,
    UnderAttack = 3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SoundPing {
    pub pos: Vec2,
    pub kind: PingKind,
    pub faction: FactionId,
    pub ttl_ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FxKind {
    Chop = 0,
    Mine = 1,
    Muzzle = 2,
    Hit = 3,
    Explosion = 4,
    Build = 5,
    Upgrade = 6,
    AirdropLand = 7,
    LootPickup = 8,
    UnitDeath = 9,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FxEvent {
    pub kind: FxKind,
    pub pos: Vec2,
    pub value: i32,
    pub color_hint: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventSeverity {
    Info,
    Good,
    Warn,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameEvent {
    pub id: u32,
    pub tick: u64,
    pub severity: EventSeverity,
    pub text: String,
    pub pos: Option<Vec2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiPersonality {
    AggressiveRaider,
    FortressBuilder,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FactionState {
    pub id: FactionId,
    pub name: String,
    pub resources: ResourceBundle,
    pub personality: Option<AiPersonality>,
    pub auto_expand: bool,
    pub kills: u32,
    pub deaths: u32,
    pub buildings_razed: u32,
    pub eliminated: bool,
    pub upkeep_ok: bool,
    pub tc_alert_cd: u16,
    pub ai_raid_timer: u32,
    pub ai_started_tc: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    Ongoing,
    Victory,
    Defeat,
}
