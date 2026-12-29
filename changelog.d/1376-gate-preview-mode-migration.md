---
section: Migration notes
---
- Contributors who ran `bash .agents/gate.sh preview` run `node section.mjs engine <checkout>` in a
  clone of open-control-docs instead, after `npm ci` there and with the texts committed. A new file in
  `docs/` is registered in `docs/site.json` alone, no longer in `website/src/drafts.json` too (#1376).
