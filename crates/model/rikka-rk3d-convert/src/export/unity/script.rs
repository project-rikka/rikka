use rikka_unity::{ConstraintKind, UnityGuid, UnityYaml};

const MODULAR_AVATAR: &str = "1.20.1";
pub(super) const MODULAR_AVATAR_MINIMUM: &str = "1.18.0";

const PHYSBONES: UnityGuid = UnityGuid::new(0x2a2c_0520_4084_d904_aa49_45cc_ff20_d8e5);
const CONTACTS: UnityGuid = UnityGuid::new(0x80f1_b806_7b07_60e4_bb45_023b_c2e9_de66);
const CONSTRAINTS: UnityGuid = UnityGuid::new(0x58e2_f01a_2426_1a14_cb82_e6d3_399e_8b16);
const AVATARS: UnityGuid = UnityGuid::new(0x67cc_4cb7_839c_d374_1b63_733d_5adf_0442);
const PIPELINE: UnityGuid = UnityGuid::new(0x4ecd_63ef_f847_044b_68db_9453_ce21_9299);

const SOURCE: i64 = 11_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Script {
    PhysBone,
    PhysBoneCollider,
    ContactSender,
    ContactReceiver,
    Constraint(ConstraintKind),
    AvatarDescriptor,
    PipelineManager,
    MenuInstaller,
    MenuItem,
    ObjectToggle,
    ShapeChanger,
    MaterialSetter,
    MeshCutter,
    UvTileFilter,
}

impl Script {
    fn place(self) -> (i64, UnityGuid) {
        let source = |guid| (SOURCE, UnityGuid::new(guid));
        match self {
            Self::PhysBone => (1_661_641_543, PHYSBONES),
            Self::PhysBoneCollider => (-1_631_200_402, PHYSBONES),
            Self::ContactSender => (-802_764_141, CONTACTS),
            Self::ContactReceiver => (-1_450_912_254, CONTACTS),
            Self::Constraint(kind) => (
                match kind {
                    ConstraintKind::Position => 1_116_338_486,
                    ConstraintKind::Rotation => 1_788_371_120,
                    ConstraintKind::Scale => 41_250_163,
                    ConstraintKind::Parent => 575_728_033,
                    ConstraintKind::Aim => -926_596_935,
                    ConstraintKind::LookAt => -372_946_275,
                },
                CONSTRAINTS,
            ),
            Self::AvatarDescriptor => (542_108_242, AVATARS),
            Self::PipelineManager => (-1_427_037_861, PIPELINE),
            Self::MenuInstaller => source(0x7ef8_3cb0_c23d_4d7c_9d41_021e_544a_1978),
            Self::MenuItem => source(0x3b29_d450_07c5_493d_926d_2cd4_5a48_9529),
            Self::ObjectToggle => source(0xa162_bb8e_c7e2_4a5a_bcf4_5788_7f1d_f3fa),
            Self::ShapeChanger => source(0x2db4_41f5_89c3_407b_b6fb_5f02_ff8a_b541),
            Self::MaterialSetter => source(0x0adf_3357_1164_4e34_b6c6_35e9_4ae6_1fa7),
            Self::MeshCutter => source(0x7627_26b8_618c_ac74_19e3_9bdc_2b57_2b3d),
            Self::UvTileFilter => source(0x8c38_d6a0_64db_e9b9_1f24_ee30_e85c_3c4f),
        }
    }

    pub(super) fn reference(self) -> UnityYaml {
        let (id, guid) = self.place();
        UnityYaml::imported(id, guid)
    }

    fn is_modular_avatar(self) -> bool {
        self.place().0 == SOURCE
    }

    pub(super) fn preamble(self) -> Option<(&'static str, UnityYaml)> {
        self.is_modular_avatar().then(|| {
            let versions = UnityYaml::fields([
                ("UpdatedAtVersion", MODULAR_AVATAR.into()),
                ("MinimumVersion", MODULAR_AVATAR_MINIMUM.into()),
            ]);
            ("_modularAvatarVersionTag", versions)
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::PhysBone => "phys-bone",
            Self::PhysBoneCollider => "phys-bone-collider",
            Self::ContactSender => "contact-sender",
            Self::ContactReceiver => "contact-receiver",
            Self::Constraint(_) => "constraint",
            Self::AvatarDescriptor => "avatar-descriptor",
            Self::PipelineManager => "pipeline-manager",
            Self::MenuInstaller => "menu-installer",
            Self::MenuItem => "menu-item",
            Self::ObjectToggle => "object-toggle",
            Self::ShapeChanger => "shape-changer",
            Self::MaterialSetter => "material-setter",
            Self::MeshCutter => "mesh-cutter",
            Self::UvTileFilter => "uv-tile-filter",
        }
    }
}
