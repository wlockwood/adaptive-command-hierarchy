# Source-backed idle alignment fixture

The JSON is an exact four-unit subset of the previously exported BAR catalog:
legrail, armart, armlab and armpw. No health, damage, range, mount, sensor,
movement or resource field is tuned for this test. The adjacent provenance
receipt records the source catalog and subset hashes and original game version.
This is a native mechanics fixture, not a balanced encounter or teaching data.

The adapter unit test builds a world through its actual configuration path,
then advances native ticks without bot movement orders. Both owning sides are
checked. A legrail facing away cannot fire its ground rail through the rear
of its restricted cone; enabling the explicit idle hull policy makes it turn
and damage an actual armlab. Its separate anti-air mount cannot substitute.
An armart already uses the existing yaw-limit hull alignment, so its complete
native trajectory remains identical with the new option off and on. Neither
case may translate while aligning. This distinguishes native mechanism
qualification from the separate live bot comparisons, where a movement order
can legitimately prevent idle alignment from activating.
