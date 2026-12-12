#!/usr/bin/env python3
"""Check active tabs and window suspension on native Wayland."""
from cargo_test_support import cargo_binary
from clipboard_test_support import ReadProbe
from test_support import AppFixture, create_tab_when_connected, wait_for
from wayland_test_support import WaylandInput, ensure_wayland_session

ensure_wayland_session()
with AppFixture(env={"GTK_A11Y": "none"}) as desktop, AppFixture() as server, WaylandInput() as native:
    server.rpc("connection-edit", connection="local", remote_access=dict(
        enabled=True, listen_address="127.0.0.1:0", authentication=dict(mode="none")))
    server.start(cargo_binary("gmux"), "serve")
    address = wait_for(lambda: server.rpc("status")["bound_address"])
    desktop.rpc("connection-add", name="server", address=address, authentication=dict(mode="none"))
    desktop.start_app(cargo_binary("gmux-gtk"))

    def enable(connection, owner):
        created = create_tab_when_connected(desktop.env["GMUX_SOCKET"], connection=connection)
        probe = ReadProbe(owner, created["pane"])
        probe.write("\x1b[?2033h")
        wait_for(lambda: probe.bytes() == visible)
        return probe

    visible, hidden = b"\x1b[?999;1n", b"\x1b[?999;2n"
    local = enable("local", desktop)
    remote = enable("server", server)
    wait_for(lambda: local.bytes() == visible + hidden)
    desktop.rpc("focus", connection="local", pane=local.pane)
    wait_for(lambda: remote.bytes() == visible + hidden and local.bytes() == visible + hidden + visible)

    native.key(0xffeb, True)  # Super_L
    native.key(ord("h"), True)
    native.key(ord("h"), False)
    native.key(0xffeb, False)
    wait_for(lambda: local.bytes() == (visible + hidden) * 2)
