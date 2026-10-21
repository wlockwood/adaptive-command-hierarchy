# Cover-destruction inspector fixture

One synthetic development raider per side (`dev-long`, range 220) faces the other across the
`offset-cover` map's single captured blocker (`synthetic-cover`, a 32 x 48 footprint at
392, 232 with fire height 60). The shots are intercepted and the cover is destroyed during
the episode, so a referee replay shows the native cover and then its actual disappearance.

Values are illustrative synthetic data, not BAR unit or feature statistics. The catalog and
map are shared with `examples/selection-development/inputs`; this folder is outside the
formation-comparison scan on purpose.

```powershell
ach-runner --scenario examples/cover-destruction/cover-destruction.json --out runs/my-cover-destruction
```
