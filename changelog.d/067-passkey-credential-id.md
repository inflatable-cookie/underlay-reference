# Fix passkey sign-in and credential ID uniqueness

- Passkey sign-in and step-up now find saved passkeys by their credential ID.
- A new migration makes passkey credential IDs unique. It stops, changing
  nothing, if duplicates already exist.
