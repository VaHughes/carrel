// The page side of the desktop reader, injected by the application into an
// isolated world: the document itself runs no script at all.
//
// It holds no reading state. Rust sends page positions as text-node index
// plus UTF-16 offset (the emitter's segment table, converted in Rust), and
// this script only paints them, scrolls to them, and reports the position at
// the top of the view back.
(() => {
  "use strict";
  let nodes = [];
  let index = new Map();
  let target = null;
  let moved = false;
  let timer = 0;
  let pageId = 0;
  let frame = 0;

  const post = (message) => window.webkit.messageHandlers.carrel.postMessage(message);

  const build = () => {
    nodes = [];
    index = new Map();
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      index.set(n, nodes.length);
      nodes.push(n);
    }
  };

  const at = (seg, off) => [nodes[seg], Math.min(off, nodes[seg].length)];

  const rangeOf = (q) => {
    const r = document.createRange();
    r.setStart(...at(q[0], q[1]));
    r.setEnd(...at(q[2], q[3]));
    return r;
  };

  // The text position at the top of the view, or null above the first text.
  const top = () => {
    const left = document.body.getBoundingClientRect().left;
    for (const x of [left + 40, innerWidth / 2]) {
      for (const y of [8, 24, 48]) {
        const r = document.caretRangeFromPoint(x, y);
        if (r && index.has(r.startContainer)) return [index.get(r.startContainer), r.startOffset];
      }
    }
    // Nothing but an image, a rule or a gap under the probe: the first text
    // whose box ends below the top edge. Text nodes run in reading order, so
    // a binary search finds it.
    const bottom = (n) => {
      const r = document.createRange();
      r.selectNodeContents(n);
      const rects = r.getClientRects();
      return rects.length ? rects[rects.length - 1].bottom : -Infinity;
    };
    let lo = 0;
    let hi = nodes.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (bottom(nodes[mid]) > 0) hi = mid; else lo = mid + 1;
    }
    if (lo < nodes.length) return [lo, 0];
    return nodes.length ? [nodes.length - 1, nodes[nodes.length - 1].length] : null;
  };

  const far = () => {
    const room = document.documentElement.scrollHeight - innerHeight;
    return room > 0 ? Math.round((1000 * scrollY) / room) : 1000;
  };

  const position = () => ({ kind: "top", pageId, at: top(), permille: far() });

  const report = () => post(position());

  // Say when the page as it is now has been drawn: a frame callback runs
  // before its frame is, so the second one follows the first frame.
  const painted = () => {
    const id = pageId;
    requestAnimationFrame(() => requestAnimationFrame(() => post({ kind: "painted", pageId: id })));
  };

  const scrollToTarget = () => {
    if (!target) return;
    const rect = rangeOf([target[0], target[1], target[0], target[1]]).getBoundingClientRect();
    // Landing at the top keeps a little air above the line, so a heading
    // is not clipped by the edge; the probe in top() still finds it.
    const air = target[2] === 0 ? 12 : 0;
    scrollTo(0, scrollY + rect.top - target[2] * innerHeight - air);
  };

  addEventListener("scroll", () => {
    clearTimeout(timer);
    timer = setTimeout(report, 350);
    // How far, once a frame at most: the ribbon in the window follows it.
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      post({ kind: "far", pageId, permille: far() });
    });
  }, { passive: true });
  for (const kind of ["wheel", "keydown", "mousedown", "touchstart"]) {
    addEventListener(kind, () => { moved = true; }, { passive: true, capture: true });
  }
  // An image that finishes loading above the target pushes it down: put it
  // back, unless the reader has moved since.
  addEventListener("load", () => { if (!moved) scrollToTarget(); }, true);

  window.carrel = {
    // Index the page and check it against the segment lengths Rust holds.
    ready(lengths, id) {
      if (location.search !== "?carrel-page=" + id) return false;
      pageId = id;
      // WebKit's parser splits a text run past 65,536 units into adjacent
      // nodes; the emitter wrote one. Join them back before counting.
      document.body.normalize();
      build();
      return nodes.length === lengths.length && nodes.every((n, i) => n.length === lengths[i]);
    },
    // Say where the view is now.
    report,
    painted,
    position,
    // Scroll so text position (seg, off) sits `frac` of the way down the view.
    to(seg, off, frac) {
      if (seg >= nodes.length) return;
      target = [seg, off, frac];
      moved = false;
      scrollToTarget();
    },
    // Paint every match, mark the current one, and bring it into view.
    mark(all, current) {
      CSS.highlights.clear();
      if (all.length) CSS.highlights.set("carrel-match", new Highlight(...all.map(rangeOf)));
      window.carrel.current(current);
    },
    current(current) {
      CSS.highlights.delete("carrel-current");
      if (!current) return;
      const r = rangeOf(current);
      CSS.highlights.set("carrel-current", new Highlight(r));
      const rect = r.getBoundingClientRect();
      if (rect.top < 0 || rect.bottom > innerHeight) scrollBy(0, rect.top - innerHeight / 3);
    },
  };
})();
