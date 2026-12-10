---
id: d_01FIXTURE0000000000000000
theorize: 1
tags: [fixture]
---

# Basics

Some prose with maths $\mu = 0.3$.

```th {#c_01FIXTURE00000000000001 name="setup"}
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y, x + mu*y)
```

```python {#c_01FIXTURE00000000000002 run=manual}
import numpy as np
print(np.pi)
```

```rust
fn shown_never_run() {}
```

::: view {#v_01FIXTURE00000000000001 phase_plane field=F}
xrange: [-2, 2]
:::

Done.
