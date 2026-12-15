"""u2shim M21 unit tests — G8 Session object model + G10 settings
semantics, exercised with fake devices (no agent/device needed)."""
import os
import socket
import sys
import time
import unittest
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.join(os.path.dirname(__file__),
                                "..", "..", "compat"))
import u2shim  # noqa: E402


def _bare_device(**attrs):
    """A Device without an agent conn — host-side logic only."""
    d = u2shim.Device.__new__(u2shim.Device)
    for k, v in attrs.items():
        setattr(d, k, v)
    return d


class TestSettingsValidation(unittest.TestCase):
    def setUp(self):
        self.s = u2shim._Settings()

    def test_xpath_debug_requires_bool(self):
        with self.assertRaises(TypeError):
            self.s["xpath_debug"] = 1
        self.s["xpath_debug"] = True
        self.assertTrue(self.s["xpath_debug"])
        self.s["xpath_debug"] = False
        self.assertFalse(self.s["xpath_debug"])

    def test_wait_timeout_number(self):
        self.s["wait_timeout"] = 19.0
        self.assertEqual(self.s["wait_timeout"], 19.0)
        self.s["wait_timeout"] = 10
        self.assertEqual(self.s["wait_timeout"], 10)
        with self.assertRaises(TypeError):
            self.s["wait_timeout"] = "10"
        with self.assertRaises(TypeError):
            self.s["wait_timeout"] = True  # bool is not a number here
        with self.assertRaises(ValueError):
            self.s["wait_timeout"] = -1

    def test_operation_delay_tuple(self):
        self.s["operation_delay"] = (1, 0)
        self.assertEqual(self.s["operation_delay"], (1, 0))
        self.s["operation_delay"] = [0, 2]  # list coerced to tuple
        self.assertEqual(self.s["operation_delay"], (0, 2))
        for bad in (5, "x", (1,), (1, 2, 3), ("a", 0)):
            with self.assertRaises(TypeError):
                self.s["operation_delay"] = bad

    def test_operation_delay_methods_list(self):
        self.s["operation_delay_methods"] = ["press", "click"]
        self.assertEqual(self.s["operation_delay_methods"],
                         ["press", "click"])
        for bad in ("press", [1], 3):
            with self.assertRaises(TypeError):
                self.s["operation_delay_methods"] = bad

    def test_unknown_keys_transparent(self):
        self.s["my_fixture_flag"] = "anything"
        self.assertEqual(self.s["my_fixture_flag"], "anything")

    def test_defaults(self):
        self.assertEqual(self.s["wait_timeout"], 20.0)
        self.assertEqual(self.s["operation_delay"], (0.0, 0.0))
        self.assertIn("click", self.s["operation_delay_methods"])


class TestWaitTimeoutCoupling(unittest.TestCase):
    def test_wait_timeout_property_and_implicitly_wait(self):
        d = _bare_device()
        self.assertEqual(d.wait_timeout, 20.0)
        d.settings["wait_timeout"] = 19.0
        self.assertEqual(d.wait_timeout, 19.0)
        d.implicitly_wait(15)
        self.assertEqual(d.settings["wait_timeout"], 15)

    _XML = ('<hierarchy><node text="hi" bounds="[0,0][10,10]" '
            'index="0"/></hierarchy>')

    def test_wait_uses_settings_wait_timeout(self):
        d = _bare_device()
        d.dump_hierarchy = lambda: self._XML
        d.settings["wait_timeout"] = 0.3
        start = time.time()
        self.assertFalse(d(textContains="absent").wait())
        self.assertLess(time.time() - start, 2.0)

    def test_wait_gone_uses_settings_wait_timeout(self):
        d = _bare_device()
        d.dump_hierarchy = lambda: self._XML
        d.settings["wait_timeout"] = 0.3
        start = time.time()
        # textContains forces the host-filter path (bare device has no
        # agent conn for the wire QUERY path); node stays → False.
        self.assertFalse(d(textContains="hi").wait_gone())
        self.assertLess(time.time() - start, 2.0)


class TestOperationDelay(unittest.TestCase):
    def test_delay_before_and_after(self):
        d = _bare_device()
        d.settings["operation_delay"] = (0.05, 0.05)
        d.settings["operation_delay_methods"] = ["click"]
        start = time.time()
        d._op_delay("click", "before")
        d._op_delay("click", "after")
        self.assertGreaterEqual(time.time() - start, 0.09)

    def test_method_not_in_methods_list_skips(self):
        d = _bare_device()
        d.settings["operation_delay"] = (0.5, 0.5)
        d.settings["operation_delay_methods"] = ["press"]
        start = time.time()
        d._op_delay("click", "before")
        d._op_delay("click", "after")
        self.assertLess(time.time() - start, 0.2)


class _FakeDevice:
    """Duck-typed device for Session (no agent needed)."""

    def __init__(self, pkg="io.test"):
        self.pkg = pkg
        self.cur = {"package": pkg, "pid": 1}
        self.started, self.stopped = [], []

    def app_start(self, pkg, **kw):
        self.started.append(pkg)
        self.cur = {"package": pkg, "pid": 2}
        return True

    def app_wait(self, pkg, timeout=20.0, front=False):
        return self.cur["pid"]

    def app_current(self):
        return self.cur

    def app_stop(self, pkg):
        self.stopped.append(pkg)
        self.cur = {"package": "com.other", "pid": 9}


class TestSession(unittest.TestCase):
    def test_running_and_session_broken(self):
        dev = _FakeDevice()
        sess = u2shim.Session(dev, "io.test")
        self.assertTrue(sess.running())
        dev.app_stop("io.test")
        self.assertFalse(sess.running())
        with self.assertRaises(u2shim.SessionBrokenError):
            sess(text="x")

    def test_context_exit_stops_app(self):
        dev = _FakeDevice()
        with dev and u2shim.Session(dev, "io.test") as sess:
            self.assertTrue(sess.running())
        self.assertEqual(dev.stopped, ["io.test"])
        self.assertFalse(sess.running())

    def test_attach_does_not_launch(self):
        dev = _FakeDevice()
        sess = u2shim.Session(dev, "io.test", attach=True)
        self.assertEqual(dev.started, [])
        self.assertTrue(sess.running())

    def test_delegates_to_device(self):
        dev = _FakeDevice()
        sess = u2shim.Session(dev, "io.test")
        self.assertIs(sess.app_current.__func__, dev.app_current.__func__)


class TestStubs(unittest.TestCase):
    def test_jsonrpc_passthrough(self):
        d = _bare_device()
        d.a = object()
        self.assertIs(d.jsonrpc, d.a)

    def test_xpath_stub_errors_honestly(self):
        # xpath-lite era: d.xpath(x) returns a lite selector — honesty
        # moved to eval-time NIE for axes outside the subset.
        d = _bare_device()
        lite = d.xpath("anything")
        self.assertIsInstance(lite, u2shim._XPathLite)
        d.dump_hierarchy = lambda: "<hierarchy/>"
        with self.assertRaises(NotImplementedError):
            d.xpath("//x[position()=1]").exists

    def test_xpath_stub_hasattr_not_blown(self):
        # d.xpath is now a bound method — hasattr() probing on it stays
        # False for unknown names (was the _XPathStub.__getattr__ fix).
        d = _bare_device()
        self.assertFalse(hasattr(d.xpath, "parent"))
        self.assertTrue(hasattr(d.xpath("App"), "parent"))


class TestSerialEnv(unittest.TestCase):
    """Device() falls back to PILOTDROID_SERIAL; explicit arg wins —
    same contract as the Rust CLI's env fallback."""

    def _mk(self, serial=None):
        class _A:
            def hello(self):
                return {"payload": {"caps": 0}}

        return u2shim.Device(port=1, serial=serial, agent=_A())

    def test_env_fallback(self):
        old = os.environ.get("PILOTDROID_SERIAL")
        os.environ["PILOTDROID_SERIAL"] = "envdev"
        try:
            self.assertEqual(self._mk().serial, "envdev")
        finally:
            if old is None:
                del os.environ["PILOTDROID_SERIAL"]
            else:
                os.environ["PILOTDROID_SERIAL"] = old

    def test_explicit_serial_wins(self):
        os.environ["PILOTDROID_SERIAL"] = "envdev"
        try:
            self.assertEqual(self._mk(serial="explicit").serial,
                             "explicit")
        finally:
            del os.environ["PILOTDROID_SERIAL"]


class TestPidofFallback(unittest.TestCase):
    """app_wait must not die when `pidof` returns nothing — custom
    android:process names (pkg:remote) are found via the ps scan."""

    def test_remote_process_name(self):
        d = _bare_device()
        outputs = {"pidof io.test": "",
                   "ps -A -o PID,NAME": "PID NAME\n777 io.test:remote\n"}
        d.shell = lambda c: u2shim.ShellResponse(
            outputs.get(c, ""), 0)
        d.app_current = lambda: {"package": "com.other"}
        self.assertEqual(d.app_wait("io.test", timeout=1, front=False),
                         777)


class TestWatcherError(unittest.TestCase):
    def test_run_async_failure_observable(self):
        # media_connect blowing up must surface via last_error +
        # running()==False, not a silently dead thread.
        import socket as _s
        d = _bare_device()
        d._media_forward = lambda: ("x", 0)
        d.caps = 0x400
        w = u2shim._Watcher(d)
        def boom(_):
            raise _s.timeout("media refused")
        old = u2shim.media_connect
        u2shim.media_connect = boom
        try:
            w._running = True
            w._run_async()
        finally:
            u2shim.media_connect = old
        self.assertIsInstance(w.last_error, _s.timeout)
        self.assertFalse(w._running)


class TestXPathLite(unittest.TestCase):
    """d.xpath(x) — host-side approximation (one dump per query).
    Fake device: dump_hierarchy returns a fixed a11y tree."""

    _XML = (
        '<hierarchy>'
        '<node resource-id="android:id/list" class="android.widget.ListView"'
        ' scrollable="true" bounds="[0,100][1000,2000]" text="">'
        '<node text="App" bounds="[0,100][1000,300]" index="0"/>'
        '<node text="Alarm" bounds="[0,300][1000,500]" index="1"/>'
        '<node text="Accessibility" bounds="[0,500][1000,700]" index="2"/>'
        '</node>'
        '<node resource-id="io.test:id/field" text="hello"'
        ' bounds="[0,2100][500,2200]" index="0"/>'
        '</hierarchy>')

    def _d(self, xml=None):
        d = _bare_device()
        d.dump_hierarchy = lambda: xml or self._XML
        return d

    # -- shorthand translation / eval ------------------------------------
    def test_shorthand_text(self):
        self.assertEqual(len(u2shim._xp_eval(
            ET.fromstring(self._XML), "App")), 1)

    def test_shorthand_fuzzy_contains(self):
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(root, "%ccessibility")), 1)
        self.assertEqual(len(u2shim._xp_eval(root, "Accessibilit%")), 1)
        self.assertEqual(len(u2shim._xp_eval(root, "%cessib%")), 1)

    def test_shorthand_like_three_states(self):
        # u2 SQL-LIKE: v%=prefix, %v=suffix, %v%=contains — NOT a
        # blanket-contains collapse (was the M24 drift fix).
        root = ET.fromstring(
            '<hierarchy><node text="App"/><node text="Apple"/>'
            '<node text="Pineapple"/></hierarchy>')
        self.assertEqual(len(u2shim._xp_eval(root, "App%")), 2)
        self.assertEqual(len(u2shim._xp_eval(root, "%pple")), 2)
        self.assertEqual(len(u2shim._xp_eval(root, "%pp%")), 3)
        self.assertEqual(len(u2shim._xp_eval(root, "%App")), 1)
        self.assertEqual(len(u2shim._xp_eval(root, "%")), 0)

    def test_xp_match_like_states(self):
        el = ET.fromstring('<node text="Pineapple"/>')
        self.assertTrue(u2shim._xp_match(el, "%apple"))
        self.assertTrue(u2shim._xp_match(el, "Pine%"))
        self.assertTrue(u2shim._xp_match(el, "%eappl%"))
        self.assertFalse(u2shim._xp_match(el, "%pine"))
        self.assertFalse(u2shim._xp_match(el, "apple%"))

    def test_shorthand_at_id_and_bare_rid(self):
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(root, "@android:id/list")), 1)
        self.assertEqual(
            len(u2shim._xp_eval(root, "io.test:id/field")), 1)

    def test_native_elementpath_and_contains(self):
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(root, "//*[@text='App']")), 1)
        self.assertEqual(
            len(u2shim._xp_eval(root, "//*[@text='Nope']")), 0)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//*[contains(@text,'Alarm')]")), 1)

    def test_supported_axes_no_longer_nie(self):
        # Track B: and/or + axes are in the common surface now
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//node[@text='App' and @index='0']")), 1)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//node[@text='App' or @text='Nope']")), 1)
        self.assertEqual(u2shim._xp_eval(
            root, "//node[@text='App']/parent::*")[0]
            .get("resource-id"), "android:id/list")
        self.assertEqual(len(u2shim._xp_eval(
            root, "//*[contains(@text,'App') and @bounds]")), 1)

    def test_u2_semantics_class_as_tag(self):
        # t2根因①:u2 PageSource语义——tag=class重写,//android.widget.X命中
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//android.widget.ListView")), 1)
        # classless节点保持tag=node(u2 `or "node"`同语义)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//node[@text='App']")), 1)
        # //*根包含(t2根因②):hierarchy根元素计入
        hits = u2shim._xp_eval(root, "//*")
        self.assertTrue(any(h.tag == "hierarchy" for h in hits))

    def test_u2_semantics_shorthand_attr_expansion(self):
        # t2根因③:裸文本三attr或——resource-id精准命中也算
        root = ET.fromstring(self._XML)
        self.assertEqual(len(u2shim._xp_eval(root, "hello")), 1)  # text
        # %LIKE两attr(text+content-desc):desc-only节点可命中
        xml = ('<hierarchy><node text="" content-desc="Profile pic"'
               ' class="android.widget.ImageView"/></hierarchy>')
        r2 = ET.fromstring(xml)
        self.assertEqual(len(u2shim._xp_eval(r2, "%Profile%")), 1)
        self.assertEqual(len(u2shim._xp_eval(r2, "Profile pic")), 1)

    def test_u2_semantics_invisible_char_strip(self):
        # t2根因④:零宽字符strip——脏文本精确匹配不脱靶
        xml = ('<hierarchy><node text="Net\u200bwork"'
               ' class="android.widget.TextView"/></hierarchy>')
        root = ET.fromstring(xml)
        self.assertEqual(len(u2shim._xp_eval(
            root, "//*[@text='Network']")), 1)

    def test_unsupported_axis_raises_nie(self):
        root = ET.fromstring(self._XML)
        for bad in ["//x[position()=1]", "//x[last()]",
                    "//x[text()='y']", "//x/following::*"]:
            with self.assertRaises(NotImplementedError, msg=bad):
                u2shim._xp_eval(root, bad)

    # -- _XPathLite API ---------------------------------------------------
    def test_exists_get_text_all(self):
        d = self._d()
        self.assertTrue(d.xpath("App").exists)
        self.assertFalse(d.xpath("Nope").exists)
        self.assertEqual(d.xpath("App").get_text(), "App")
        self.assertEqual(len(d.xpath("//*[@text]").all()), 5)
        self.assertEqual(len(d.xpath("//*[@text='App']").all()), 1)

    def test_wait_hit_and_miss(self):
        d = self._d()
        d.settings["wait_timeout"] = 0.3
        self.assertTrue(d.xpath("App").wait())
        self.assertFalse(d.xpath("Nope").wait())

    def test_click_by_bounds_center(self):
        d = self._d()
        hits = []
        d.click = lambda x, y: hits.append((x, y)) or True
        d.xpath("App").click()
        self.assertEqual(hits, [(500, 200)])  # bounds [0,100][1000,300]

    def test_info_shape(self):
        d = self._d()
        info = d.xpath("io.test:id/field").info
        self.assertEqual(info["resourceId"], "io.test:id/field")
        self.assertEqual(info["text"], "hello")
        self.assertEqual(info["bounds"]["right"], 500)

    def test_parent_matching_ancestor(self):
        d = self._d()
        p = d.xpath("App").parent("@android:id/list")
        self.assertIsNotNone(p)
        self.assertEqual(p.info["resourceId"], "android:id/list")
        # unmatched ancestor arg → climbs to root → None
        self.assertIsNone(d.xpath("App").parent("@no/such"))

    def test_scroll_to_finds_target_after_swipe(self):
        d = self._d()
        xmls = [self._XML,
                '<hierarchy><node text="Target"'
                ' bounds="[0,0][1,1]"/></hierarchy>']
        d.dump_hierarchy = lambda: xmls.pop(0) if xmls else xmls[-1]
        d.swipe = lambda *a, **kw: True
        el = d.xpath("@android:id/list").scroll_to("Target")
        self.assertIsNotNone(el)
        self.assertEqual(el.get_text(), "Target")

    def test_scroll_dot_to(self):
        state = {"n": 0}

        class _A:
            def query(self, sel):
                if sel.get("text") and state["n"] < 1:
                    return {"payload": {"found": False}}
                return {"payload": {"found": True,
                                    "node": {"bounds": [0, 100, 1000, 2000]}}}
        d = self._d()
        d.a = _A()
        dumps = [self._XML, '<hierarchy><node scrollable="true"'
                 ' bounds="[0,100][1000,2000]"/></hierarchy>']
        d.dump_hierarchy = lambda: dumps[min(state["n"], 1)]
        d.swipe = lambda *a, **kw: state.__setitem__("n", state["n"] + 1)
        self.assertTrue(d(scrollable=True).scroll.to(text="Target"))
        self.assertEqual(state["n"], 1)

        # target never appears → end-of-content → False after one swipe
        class _A2:
            def query(self, sel):
                if sel.get("text"):
                    return {"payload": {"found": False}}
                return {"payload": {"found": True,
                                    "node": {"bounds": [0, 100, 1000, 2000]}}}
        d2 = self._d()
        d2.a = _A2()
        d2.dump_hierarchy = lambda: self._XML
        n = [0]
        d2.swipe = lambda *a, **kw: n.__setitem__(0, n[0] + 1)
        self.assertFalse(d2(scrollable=True).scroll.to(text="Nope"))
        self.assertEqual(n[0], 1)

        d3 = self._d()
        d3.a = _A()
        with self.assertRaises(ValueError):
            d3(scrollable=True).scroll.to()

    def test_get_missing_raises_u2_not_found(self):
        d = self._d()
        d.settings["wait_timeout"] = 0.1
        with self.assertRaises(u2shim.UiObjectNotFoundError):
            d.xpath("Nope").get()

    def test_xpath_method_attr_probing(self):
        # bound-method surface: hasattr probing still False for unknown
        d = self._d()
        self.assertFalse(hasattr(d.xpath, "nosuch"))
        self.assertTrue(hasattr(d.xpath("x"), "parent"))

    # -- watcher xpath shorthand -------------------------------------------
    def test_watcher_when_xpath_to_wire(self):
        w = u2shim._Watcher.__new__(u2shim._Watcher)
        w._rules = []
        w.when("//*[@text='OK']").click()
        self.assertEqual(w._rules[-1][0]["text"], "OK")
        w.when("@io.test:id/field").click()
        self.assertEqual(w._rules[-1][0]["resourceId"],
                         "io.test:id/field")
        # non-wireable but xpath-lite-evaluable → host-poll rule
        w.when("//*[contains(@text,'x')]").call(lambda: None)
        self.assertEqual(w._rules[-1][0]["_xpath"],
                         "//*[contains(@text,'x')]")
        # and/or now evaluable → host-poll rule (Track B)
        w.when("//*[@a='1' and @b='2']").call(lambda: None)
        self.assertEqual(w._rules[-1][0]["_xpath"],
                         "//*[@a='1' and @b='2']")
        # still beyond the subset → fail-fast NIE
        with self.assertRaises(NotImplementedError):
            w.when("//*[position()=1]")


class TestXPathAxes(unittest.TestCase):
    """Track B — axes/predicates/position over the dump tree
    (u2 常见面: sibling/ancestor/parent/descendant + [n] + and/or)."""

    _XML = (
        '<hierarchy>'
        '<node class="ListView" resource-id="android:id/list">'
        '<node text="A" index="0" clickable="true"/>'
        '<node text="B" index="1"/>'
        '<node class="Button" text="C" index="2"/>'
        '</node>'
        '<node text="Foot" index="0"/>'
        '</hierarchy>')

    def _e(self, x):
        return u2shim._xp_eval(ET.fromstring(self._XML), x)

    def test_positional_predicate(self):
        hits = self._e("//*[@resource-id='android:id/list']/*[2]")
        self.assertEqual(hits[0].get("text"), "B")
        hits = self._e("//*[@resource-id='android:id/list']"
                       "/*[@class='Button'][1]")
        self.assertEqual(hits[0].get("text"), "C")
        self.assertEqual(
            self._e("//*[@resource-id='android:id/list']/*[9]"), [])

    def test_descendant_position_is_per_parent(self):
        # XPath spec: //*[n] = the nth node-child of EACH parent,
        # not the nth of the flat descendant list (t12 defect B —
        # flat counting returned ['A'] instead of per-parent seconds).
        xml = ('<hierarchy>'
               '<node class="L"><node text="A"/><node text="B"/></node>'
               '<node class="R"><node text="C"/><node text="D"/></node>'
               '</hierarchy>')
        root = ET.fromstring(xml)
        got = [e.get("text") or e.get("class")
               for e in u2shim._xp_eval(root, "//*[2]")]
        self.assertEqual(got, ["B", "R", "D"])  # B(L's 2nd), R(root's
        # 2nd), D(R's 2nd) — flat doc-order would wrongly give ['A']
        got = [e.get("text") or e.get("class")
               for e in u2shim._xp_eval(root, "//*[@text][2]")]
        self.assertEqual(got, ["B", "D"])  # tag+predicate filter first
        got = [e.get("text") or e.get("class")
               for e in u2shim._xp_eval(root, "//*[1]")]
        # t2根因②后:hierarchy根作为document-node child计入position 1
        # (lxml权威对照同结果['hierarchy','L','A','C'])——首元素None即根
        self.assertEqual(got, [None, "L", "A", "C"])

    def test_neq_predicate(self):
        # t12 defect A: '!' was missing from the predicate lexer so
        # [@a!='v'] parsed attr 'a!' — silent empty set, never an error.
        xml = ('<hierarchy><node text="A"/><node text="B"/>'
               '<node/></hierarchy>')
        root = ET.fromstring(xml)
        got = [e.get("text") for e in
               u2shim._xp_eval(root, "//*[@text!='A']")]
        self.assertEqual(got, ["B"])  # absent @text does NOT match
        # (XPath: != is a node-set compare — not(@text='A') differs)
        got = [e.get("text") for e in
               u2shim._xp_eval(root, "//*[@text != 'A']")]
        self.assertEqual(got, ["B"])  # spaced form parses the same
        self.assertEqual(u2shim._xp_eval(
            root, "//*[@text!='B' and @text!='A']"), [])
        with self.assertRaises(NotImplementedError):
            u2shim._xp_eval(root, "//*[@text!]")  # '!' without '=' fail-fast

    def test_sibling_axes(self):
        got = [e.get("text") for e in
               self._e("//*[@text='A']/following-sibling::*")]
        self.assertEqual(got, ["B", "C"])
        got = [e.get("text") for e in
               self._e("//*[@text='C']/preceding-sibling::*")]
        self.assertEqual(got, ["A", "B"])
        # sibling axis with tag filter + position
        got = self._e("//*[@text='A']"
                      "/following-sibling::*[@text='C']")
        self.assertEqual(len(got), 1)

    def test_ancestor_parent_descendant(self):
        anc = self._e("//*[@text='B']/ancestor::*")
        self.assertEqual([e.get("resource-id") or "hierarchy"
                          for e in anc],
                         ["android:id/list", "hierarchy"])
        self.assertEqual(self._e(
            "//*[@text='B']/ancestor::*[@class='ListView']")
            [0].get("resource-id"), "android:id/list")
        self.assertEqual(self._e("//*[@text='B']/parent::*")
                         [0].get("class"), "ListView")
        self.assertEqual(len(self._e(
            "//*[@class='ListView']/descendant::*")), 3)

    def test_and_or_contains_not(self):
        self.assertEqual(len(self._e(
            "//*[@text='A' and @clickable='true']")), 1)
        self.assertEqual(len(self._e(
            "//*[@text='A' and @clickable='false']")), 0)
        self.assertEqual(len(self._e(
            "//*[@text='A' or @text='C' or @text='Foot']")), 3)
        self.assertEqual(len(self._e(
            "//*[@index='0' or @index='1' and @text='B']")), 3)
        self.assertEqual(len(self._e(
            "//*[contains(@text,'o') and @clickable='true']")), 0)
        self.assertEqual(len(self._e(
            "//*[not(@clickable='true') and @text]")), 3)

    def test_nested_path_and_union(self):
        self.assertEqual(len(self._e(
            "//*[@class='ListView']//*[@text='C']")), 1)
        self.assertEqual(len(self._e(
            "//*[@text='A'] | //*[@text='Foot']")), 2)

    def test_parent_x_match_new_predicates(self):
        # .parent(x) arg accepts single-step '//tag[preds]' forms now
        d = u2shim.Device.__new__(u2shim.Device)
        d.dump_hierarchy = lambda: self._XML
        p = d.xpath("B").parent(
            "//*[@class='ListView' or @class='X']")
        self.assertIsNotNone(p)
        self.assertEqual(p.info["resourceId"], "android:id/list")


class TestImplicitlyWaitDual(unittest.TestCase):
    """d.implicitly_wait() — no arg reads, with arg sets (M24)."""

    def test_getter_setter(self):
        d = _bare_device()
        cur = d.implicitly_wait()
        self.assertEqual(cur, d.settings["wait_timeout"])
        d.implicitly_wait(7.5)
        self.assertEqual(d.implicitly_wait(), 7.5)
        self.assertEqual(d.wait_timeout, 7.5)


class TestSelectorIteration(unittest.TestCase):
    """`len(d(sel))` / `for el in d(sel)` / `d(sel)[i]` — dump+post-
    filter enumeration (u2 select_iter surface)."""

    _XML = ('<hierarchy>'
            '<node text="Row" bounds="[0,0][100,50]" index="0"/>'
            '<node text="Row" bounds="[0,50][100,100]" index="1"/>'
            '<node text="Other" bounds="[0,100][100,150]" index="2"/>'
            '</hierarchy>')

    def _d(self):
        d = _bare_device()
        d.dump_hierarchy = lambda: self._XML
        return d

    def test_len_and_iter(self):
        d = self._d()
        sel = d(textContains="Ro")
        self.assertEqual(len(sel), 2)
        self.assertEqual([n["text"] for n in sel], ["Row", "Row"])

    def test_getitem_nth(self):
        d = self._d()
        # textContains stays on the dump+post-filter path — no agent
        rows = d(textContains="Row")
        second = rows[1]
        self.assertIsInstance(second, u2shim._Selector)
        self.assertEqual(second.kw["instance"], 1)
        self.assertEqual(second.info["bounds"],
                         [0, 50, 100, 100])
        self.assertIsNone(rows[5].info)
        with self.assertRaises(TypeError):
            rows["x"]


class TestBuiltinDialogs(unittest.TestCase):
    """watch_context(builtin=True) — _BUILTIN_DIALOGS pre-armed before
    the watcher starts (no thread in the test)."""

    def test_rules_registered(self):
        d = _bare_device()
        w = u2shim._Watcher(d)
        w.start = lambda: None
        w.stop = lambda: None
        d._watcher = w
        with d.watch_context(builtin=True):
            kws = [r[0] for r in w._rules]
            self.assertIn({"packageName": "com.miui.securitycenter",
                           "text": "继续安装"}, kws)
            self.assertIn({"packageName": "com.lbe.security.miui",
                           "text": "确定"}, kws)
            self.assertTrue(
                any("resourceIdMatches" in k for k in kws))
            # bounded re-arm budgets: LBE multi-page review keeps 3
            # fires; one-shot dialogs stay fire-once
            mf = {r[0].get("packageName", r[0].get("resourceIdMatches")):
                  getattr(r[1], "_pd_max_fires", 1)
                  for r in w._rules}
            self.assertEqual(mf["com.lbe.security.miui"], 3)
            self.assertEqual(mf["com.miui.securitycenter"], 1)
        # builtin=False: nothing pre-armed
        d2 = _bare_device()
        w2 = u2shim._Watcher(d2)
        w2.start = lambda: None
        w2.stop = lambda: None
        d2._watcher = w2
        with d2.watch_context(builtin=False):
            self.assertEqual(w2._rules, [])


class TestWatcherReArmAndXPathPoll(unittest.TestCase):
    """M25 — bounded re-arm (`_pd_max_fires`) + `when("//..")` host-poll
    rules (`_xpath` sentinel → _XPathLite.exists once per pass)."""

    _XML_HIT = ('<hierarchy><node text="target-x"'
                ' bounds="[0,0][9,9]"/></hierarchy>')
    _XML_NO = '<hierarchy><node text="Nope"/></hierarchy>'

    def _dev(self, xml):
        d = _bare_device()
        d.caps = 0
        d.dump_hierarchy = lambda: xml
        return d

    def test_fire_done_default_once(self):
        fn = lambda: None
        self.assertTrue(u2shim._Watcher._fire_done(fn))
        self.assertEqual(fn._pd_fired, 1)

    def test_fire_done_budget(self):
        fn = lambda: None
        fn._pd_max_fires = 3
        self.assertFalse(u2shim._Watcher._fire_done(fn))
        self.assertFalse(u2shim._Watcher._fire_done(fn))
        self.assertTrue(u2shim._Watcher._fire_done(fn))

    def test_tick_xpath_hit_and_remove(self):
        w = u2shim._Watcher(self._dev(self._XML_HIT))
        hit = []
        w.when("//*[contains(@text,'target')]").call(
            lambda: hit.append(1))
        self.assertEqual(w._rules[0][0]["_xpath"],
                         "//*[contains(@text,'target')]")
        self.assertTrue(w._tick())  # fired once → rules empty
        self.assertEqual(hit, [1])
        self.assertEqual(w._rules, [])

    def test_tick_xpath_miss_keeps_rule(self):
        w = u2shim._Watcher(self._dev(self._XML_NO))
        hit = []
        w.when("//*[contains(@text,'target')]").call(
            lambda: hit.append(1))
        self.assertFalse(w._tick())
        self.assertEqual(hit, [])
        self.assertEqual(len(w._rules), 1)

    def test_tick_rearm_counts_to_cap(self):
        w = u2shim._Watcher(self._dev(self._XML_HIT))
        hits = []

        def cb():
            hits.append(1)
        cb._pd_max_fires = 3
        w._rules.append(({"_xpath":
                         "//*[contains(@text,'target')]"}, cb))
        self.assertFalse(w._tick())  # 1/3 — stays armed
        self.assertFalse(w._tick())  # 2/3 — stays armed
        self.assertTrue(w._tick())   # 3/3 — removed
        self.assertEqual(hits, [1, 1, 1])

    def test_run_async_xpath_hostpoll(self):
        d = self._dev(self._XML_HIT)
        d._media_forward = lambda: None
        w = u2shim._Watcher(d)
        w._running = True
        hit = []
        w.when("//*[contains(@text,'target')]").call(
            lambda: hit.append(1))

        class _S:
            def settimeout(self, t):
                pass

            def close(self):
                pass

        orig_mc, orig_rf = u2shim.media_connect, u2shim.read_frame

        def rf(_ms):
            if not w._rules:
                w._running = False
            raise socket.timeout
        u2shim.media_connect = lambda _f: _S()
        u2shim.read_frame = rf
        try:
            w._run_async()
        finally:
            u2shim.media_connect = orig_mc
            u2shim.read_frame = orig_rf
        self.assertEqual(hit, [1])
        self.assertEqual(w._rules, [])

    def test_run_async_wire_hit_rearm(self):
        d = self._dev(self._XML_NO)
        d._media_forward = lambda: None
        arms = []

        class _A:
            def watch_arm(self, sel, act, poll_ms=50):
                arms.append((sel, act))
                return {"payload": {"watch_id": 7}}

            def watch_disarm(self, wid):
                pass
        d.a = _A()
        w = u2shim._Watcher(d)
        w._running = True
        hits = []

        def cb():
            hits.append(1)
        cb._pd_max_fires = 2
        w.when("//*[@text='OK']").call(cb)  # wireable: text key

        class _S:
            def settimeout(self, t):
                pass

            def close(self):
                pass

        frames = [(0, 0x0002, 0, 0,
                   {"watch_id": 7, "matched": True}),
                  (0, 0x0002, 0, 0,
                   {"watch_id": 7, "matched": True})]
        orig_mc, orig_rf = u2shim.media_connect, u2shim.read_frame

        def rf(_ms):
            if frames:
                return frames.pop(0)
            w._running = False
            raise socket.timeout
        u2shim.media_connect = lambda _f: _S()
        u2shim.read_frame = rf
        try:
            w._run_async()
        finally:
            u2shim.media_connect = orig_mc
            u2shim.read_frame = orig_rf
        self.assertEqual(hits, [1, 1])
        self.assertEqual(len(arms), 2)  # hit → re-arm → hit → removed
        self.assertEqual(w._rules, [])

    def test_when_xpath_click_taps_matched_node(self):
        # M26 shipped-hole: when("//..").click() passed the `_xpath`
        # sentinel into _Selector → ValueError swallowed by the
        # watcher loop → click never ran, rule silently removed.
        # Now the action evals the xpath and taps its center.
        xml = ('<hierarchy><node text="Dlg" '
               'bounds="[100,200][300,400]"/></hierarchy>')
        d = self._dev(xml)
        taps = []
        d.click = lambda x, y: taps.append((x, y)) or True
        w = u2shim._Watcher(d)
        w.when("//*[contains(@text,'Dlg')]").click()
        self.assertTrue(w._tick())  # host-poll hit → action → remove
        self.assertEqual(taps, [(200, 300)])  # center of [100,200][300,400]

    def test_when_xpath_click_empty_reeval_noop(self):
        # Dialog dismissed between match and action → empty re-eval
        # must be a silent no-op (no exception reaching the watcher
        # loop that would wrongly kill a still-useful rule).
        dumps = iter([
            '<hierarchy><node text="Dlg" bounds="[0,0][9,9]"/></hierarchy>',
            '<hierarchy><node text="gone"/></hierarchy>',
        ])
        d = self._dev(None)
        d.dump_hierarchy = lambda: next(dumps)
        taps = []
        d.click = lambda x, y: taps.append((x, y)) or True
        w = u2shim._Watcher(d)
        w.when("//*[contains(@text,'Dlg')]").click()
        self.assertTrue(w._tick())   # match fired, action no-op'd
        self.assertEqual(taps, [])   # vanished node → no tap, no crash


class TestDetectPortSerialBackfill(unittest.TestCase):
    """M26 — `_detect_port` returns (serial, port): serial backfilled
    from the matched forward line (u2 first-device semantics); multi-
    device forward or >1 `adb devices` with no forward → guiding error."""

    class _R:
        def __init__(self, stdout=""):
            self.stdout = stdout
            self.returncode = 0

    FWD = "ba0d072d tcp:17932 localabstract:pilotdroid_agent\n"

    def _patch(self, fwd="", devs=""):
        orig = u2shim.subprocess.run
        devout = "List of devices attached\n" + devs

        def fake(cmd, **kw):
            if cmd[1:2] == ["forward"]:
                return self._R(fwd)
            if cmd[1:2] == ["devices"]:
                return self._R(devout)
            return self._R()
        u2shim.subprocess.run = fake
        self.addCleanup(lambda: setattr(u2shim.subprocess, "run", orig))

    def test_backfill_serial_from_forward_line(self):
        self._patch(fwd=self.FWD)
        self.assertEqual(u2shim._detect_port(None),
                         ("ba0d072d", 17932))

    def test_multi_device_forward_failfast(self):
        self._patch(fwd=self.FWD +
                    "11.0.0.2:5555 tcp:27932 "
                    "localabstract:pilotdroid_agent\n")
        with self.assertRaises(RuntimeError) as e:
            u2shim._detect_port(None)
        self.assertIn("PILOTDROID_SERIAL", str(e.exception))

    def test_explicit_serial_filters(self):
        self._patch(fwd=self.FWD)
        self.assertEqual(u2shim._detect_port("ba0d072d"),
                         ("ba0d072d", 17932))

    def test_no_forward_single_device_adopts(self):
        # no forward line → `adb devices` exactly 1 → adopt serial;
        # stub the 17932 probe dead → generic actionable error.
        self._patch(devs="ba0d072d\tdevice\n")
        orig = u2shim.Agent
        u2shim.Agent = lambda port: (_ for _ in ()).throw(OSError())
        self.addCleanup(lambda: setattr(u2shim, "Agent", orig))
        with self.assertRaises(RuntimeError) as e:
            u2shim._detect_port(None)
        self.assertIn("pilotdroid-cli", str(e.exception))

    def test_no_forward_multi_device_failfast(self):
        self._patch(devs="ba0d072d\tdevice\n11.0.0.2:5555\tdevice\n")
        with self.assertRaises(RuntimeError) as e:
            u2shim._detect_port(None)
        self.assertIn("PILOTDROID_SERIAL", str(e.exception))

    def test_explicit_serial_no_forward_skips_probe(self):
        # forward row exists only for ANOTHER serial → serial-specific
        # error; the 17932 probe is skipped so a conn can't pair with a
        # `-s` flag aimed at different devices (M27 ledger edge).
        self._patch(fwd="11.0.0.2:5555 tcp:27932 "
                    "localabstract:pilotdroid_agent\n")
        orig = u2shim.Agent
        u2shim.Agent = lambda port: (_ for _ in ()).throw(OSError())
        self.addCleanup(lambda: setattr(u2shim, "Agent", orig))
        with self.assertRaises(RuntimeError) as e:
            u2shim._detect_port("ba0d072d")
        self.assertIn("ba0d072d", str(e.exception))
        self.assertNotIn("not alive", str(e.exception))


class TestMaxFiresParam(unittest.TestCase):
    """M26 — `call(fn, max_fires=N)`/`click(max_fires=N)` public
    passthrough of the re-arm budget (no private-attr hack)."""

    def test_call_max_fires(self):
        w = u2shim._Watcher(_bare_device())
        fn = lambda: None
        w.when(text="x").call(fn, max_fires=3)
        self.assertEqual(fn._pd_max_fires, 3)

    def test_click_max_fires_wireable(self):
        w = u2shim._Watcher(_bare_device())
        w.when(text="x").click(max_fires=2)
        _kw, action = w._rules[0]
        self.assertEqual(action._pd_max_fires, 2)
        self.assertTrue(action._pd_click)  # device-arm flag intact

    def test_click_max_fires_xpath(self):
        w = u2shim._Watcher(_bare_device())
        w.when("//*[contains(@text,'x')]").click(max_fires=4)
        kw, action = w._rules[0]
        self.assertIn("_xpath", kw)
        self.assertEqual(action._pd_max_fires, 4)

    def test_max_fires_below_one_raises(self):
        w = u2shim._Watcher(_bare_device())
        with self.assertRaises(ValueError):
            w.when(text="x").call(lambda: None, max_fires=0)
        with self.assertRaises(ValueError):
            w.when(text="x").click(max_fires=-1)


class TestFourFace(unittest.TestCase):
    """t15 — clipboard NIE + toast event filter + IME + screenrecord
    wiring (host-side fakes; real-device coverage in parity)."""

    def test_clipboard_nie(self):
        d = _bare_device()
        with self.assertRaises(NotImplementedError):
            _ = d.clipboard
        with self.assertRaises(NotImplementedError):
            d.clipboard = "x"

    def test_ime_methods(self):
        d = _bare_device()
        d.shell = lambda c: u2shim.ShellResponse(
            "com.foo/.BarIME\ncom.baz/.QuuxIME\n" if "ime list" in c
            else "com.foo/.BarIME\n", 0)
        self.assertEqual(d.current_ime(), "com.foo/.BarIME")
        self.assertEqual(d.ime_list(),
                         ["com.foo/.BarIME", "com.baz/.QuuxIME"])
        calls = []
        d.serial = "S"
        d._sh = lambda c: calls.append(c) or 0
        self.assertEqual(d.set_ime("com.baz/.QuuxIME"), 0)
        self.assertEqual(calls[0][-3:], ["ime", "set", "com.baz/.QuuxIME"])

    def _feed(self, frames):
        """Monkeypatch media_connect/read_frame with synthetic frames."""
        import u2shim as u
        it = iter(frames)
        u.media_connect = lambda port: socket.socket()
        def rf(ms):
            try:
                return next(it)
            except StopIteration:
                raise socket.timeout()
        u.read_frame = rf

    def test_toast_filters_notifications(self):
        saved = u2shim.media_connect, u2shim.read_frame
        try:
            self._feed([
                (1, 2, 0, 0, {"type": "toast", "pkg": "x",
                              "has_parcel": True, "text": ["notif"]}),
                (1, 2, 0, 0, {"type": "watch", "payload": {}}),
                (1, 2, 0, 0, {"type": "toast", "pkg": "y",
                              "has_parcel": False, "text": ["hi", "there"]}),
            ])
            d = _bare_device()
            d._media_forward = lambda: 1
            self.assertEqual(d.toast.get_message(timeout=3), "hi there")
            self.assertEqual(d.toast.last, "hi there")
        finally:
            u2shim.media_connect, u2shim.read_frame = saved

    def test_toast_timeout_default(self):
        saved = u2shim.media_connect, u2shim.read_frame
        try:
            self._feed([])
            d = _bare_device()
            d._media_forward = lambda: 1
            self.assertIsNone(d.toast.get_message(timeout=1))
            self.assertEqual(d.toast.get_message(timeout=1, default="d"), "d")
        finally:
            u2shim.media_connect, u2shim.read_frame = saved

    def test_toast_rejects_running_watcher(self):
        d = _bare_device()
        w = u2shim._Watcher(d)
        w._running = True
        d._watcher = w
        with self.assertRaises(RuntimeError):
            d.toast.get_message(timeout=1)

    def test_screenrecord_cycle(self):
        d = _bare_device(serial="S")
        calls = []
        d.shell = lambda c: calls.append(c) or u2shim.ShellResponse("", 0)
        d.pull = lambda s, dst: calls.append(("pull", s, dst)) or True
        pops = []
        class _P:
            def __init__(*a, **k):
                pops.append(a[1] if len(a) > 1 else k.get("args"))
            def wait(self, timeout=None):
                return 0
        saved = u2shim.subprocess.Popen
        u2shim.subprocess.Popen = _P
        try:
            with d.screenrecord("/tmp/x.mp4") as r:
                pass
        finally:
            u2shim.subprocess.Popen = saved
        self.assertIn("screenrecord", " ".join(map(str, pops[0])))
        self.assertTrue(any("pkill -INT" in str(c) for c in calls))
        self.assertTrue(any(c[0] == "pull" for c in calls if isinstance(c, tuple)))
        self.assertTrue(any("rm -f" in str(c) for c in calls))


if __name__ == "__main__":
    unittest.main()


class TestPkgValidation(unittest.TestCase):
    """t3-review M-defect pin: pkg args flow into `adb shell` command
    lines (argv is concatenated remote-side) — unvalidated input is a
    confused-deputy injection. u2shim must mirror facade.rs valid_pkg."""

    def setUp(self):
        self.d = _bare_device(serial="FAKE")

    def test_charset_mirror_rust(self):
        self.assertEqual(u2shim.Device._check_pkg("com.netease.party.huawei"),
                         "com.netease.party.huawei")
        self.assertEqual(u2shim.Device._check_pkg("a"), "a")
        for bad in ("", "x;rm -rf /", "x$(reboot)", "x y", "x`id`",
                    "x" * 257, "x|sh", "x>out", "x&reboot"):
            with self.assertRaises(ValueError, msg=bad):
                u2shim.Device._check_pkg(bad)

    def test_all_pkg_entries_reject_injection(self):
        for meth in ("app_start", "app_stop", "app_uninstall",
                     "app_clear", "app_wait"):
            with self.assertRaises(ValueError, msg=meth):
                getattr(self.d, meth)("x;echo INJECTED>/data/local/tmp/inj")
