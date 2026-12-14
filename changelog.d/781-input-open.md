---
section: Fixed
---
- **CLI:** Unix file inputs open nonblocking and check the opened regular file before
  reading, so a substituted named pipe does not wait for a writer (#781).
