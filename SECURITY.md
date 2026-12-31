# Security policy

Wesley handles the most sensitive surface on an Android phone: the
screen. The security model is that sensitive content is blocked at the
capture source, and everything else is defense in depth.

## Invariants (must never break)

1. A frame is either captured safely or not at all. Banking apps
   (bKash, Nagad, Rocket, Upay, CellFin, Astha, Citytouch and others),
   password fields and OTP screens are blocked before a frame exists,
   never captured-then-redacted.
2. Free text is scrubbed (long digit runs masked) before it may leave
   the device.
3. LocalOnly mode: nothing leaves the device, nothing is even captured.
4. Actions execute only from the typed action vocabulary, through the
   queue, and the queue refuses past its capacity bound.
5. Dry-run is the default; live device control is an explicit user act.

## Reporting

Report vulnerabilities privately to the maintainer:
raph82usa@gmail.com. Please do not open a public issue for anything that
touches the privacy gate. Fixes will be credited, and coordinated
disclosure is honored.
