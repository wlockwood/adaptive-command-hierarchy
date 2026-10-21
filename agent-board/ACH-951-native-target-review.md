# ACH-951: independent native fire-target review

Reviewed the frozen two-file ACH-949 patch and surrounding selection/locomotion/validation code. No source blocker found. Preference selection occurs after ordinary destination/throttle/hull-alignment derivation; explicit Attack retains precedence. Empty preference state preserves the old hash stream, while a nonempty map is immediately hashed. Current-contact/team/death pruning and independent Cancel/Move behavior match the approved design.

The independent reviewer initially questioned the native category check's access to authoritative target definitions. Comparing the exact baseline shows the patch factors the existing automatic-acquisition predicate unchanged; it does not expose hidden identity metadata to the ACH controller. Native weapon/category eligibility remains engine physics. The reviewer withdrew that blocker. This does not authorize controller features to read private catalog facts about unidentified enemies.

Optional coverage improvement: the unidentified radar/sonar test checks preference acceptance/persistence but could additionally assert selected-target behavior. Existing actual-target/launch/fallback tests and native firing gates remain separate. Range/category fallback is promised; fallback from every blocked/reloading/cone-infeasible shot is not.

Source evidence:561 native library tests, including14 new capability/control tests, and four180-tick exact default vectors. Strict native Clippy remains baseline-red with124 identical emissions and zero additions/removals; it is not reported as clean. Release/default ACH episode qualification remains a separate step. Patch SHA256`b02955c2af732c218fc364f821fdd90041916826609d5b250d5c24fe8065f08d`.
