# Fix the passkey rate limits

- Registering a passkey now counts once toward the hourly limit, so all 5 go
  through instead of 2.
- Passkey sign-in is limited per client. One caller can no longer block sign-in
  without an email for everyone, or block another person's email.
