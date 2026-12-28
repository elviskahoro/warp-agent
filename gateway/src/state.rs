use crate::events::EventLog;
use crate::messages::MessageStore;
use crate::proxy::ProxyState;

#[derive(Clone)]
pub struct GatewayState {
    pub proxy: ProxyState,
    pub messages: MessageStore,
    pub events: EventLog,
}