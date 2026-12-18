use discord_core::MessageId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    Start,
    After(MessageId),
}
