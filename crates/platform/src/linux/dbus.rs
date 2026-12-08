//! Appels D-Bus de l'agent, par `zbus` sans runtime asynchrone à soi
//! (`zbus::block_on`). Chaque appel a un délai : un service bloqué ne doit
//! pas bloquer le sondage.

use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn session_bus() -> Option<zbus::Connection> {
    build(zbus::conn::Builder::session())
}

pub(super) fn system_bus() -> Option<zbus::Connection> {
    build(zbus::conn::Builder::system())
}

pub(super) fn build(builder: zbus::conn::Builder<'_>) -> Option<zbus::Connection> {
    zbus::block_on(builder.method_timeout(TIMEOUT).build()).ok()
}

pub(super) fn call<B>(
    bus: &zbus::Connection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Option<zbus::Message>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    zbus::block_on(bus.call_method(Some(name), path, Some(interface), method, body)).ok()
}

/// Le nom est pris sur le bus : l'appeler ne lancera pas de service.
pub(super) fn has_owner(bus: &zbus::Connection, name: &str) -> bool {
    call(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        &(name,),
    )
    .and_then(|reply| reply.body().deserialize::<bool>().ok())
    .unwrap_or(false)
}
