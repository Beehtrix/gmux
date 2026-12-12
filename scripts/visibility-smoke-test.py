#!/usr/bin/env python3
"""Check DEC 2033 across simultaneous local and remote viewers."""
from cargo_test_support import cargo_binary
from clipboard_test_support import ReadProbe
from stream_test_support import Client
from test_support import AppFixture, wait_for


with AppFixture() as fixture:
    address = fixture.start_server(cargo_binary("gmux"))
    probe = ReadProbe(fixture)
    observer = Client(fixture, probe.pane)
    observer.send("focused", active=True)
    observer.barrier(1)
    hidden, visible = b"\x1b[?999;2n", b"\x1b[?999;1n"
    probe.write("\x1b[?2033h")
    wait_for(lambda: probe.bytes() == hidden)

    local = Client(fixture, probe.pane)
    remote = Client(fixture, probe.pane, address=address)
    local.send("subscribe", panes=[probe.pane], window_visible=True)
    wait_for(lambda: probe.bytes() == hidden + visible)
    remote.send("subscribe", panes=[probe.pane], window_visible=True)
    remote.send("focused", active=True)
    remote.barrier(2)
    local.send("subscribe", panes=[], window_visible=True)
    local.barrier(3)
    remote.send("subscribe", panes=[probe.pane], window_visible=False)
    wait_for(lambda: probe.bytes() == hidden + visible + hidden)
    remote.send("subscribe", panes=[probe.pane], window_visible=True)
    wait_for(lambda: probe.bytes() == (hidden + visible) * 2)
    remote.close()
    wait_for(lambda: probe.bytes() == (hidden + visible) * 2 + hidden)
    local.close()
    observer.close()
