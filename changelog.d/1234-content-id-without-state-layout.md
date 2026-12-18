---
section: Changed
---
- **Breaking (format):** a content id (`oce:canon1:`) no longer covers how the engine stores a
  class's state. Every content id moves once, and with it every receipt id and the content id
  in each blob header; a later change to a state layout moves none (#1234).
