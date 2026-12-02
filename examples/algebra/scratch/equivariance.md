# Is this network equivariant?

A network $f$ is equivariant under a group $G$ acting on its inputs and outputs when
$f(g dot x) = g dot f(x)$ for every $g$. The tester measures the relative error for each
element of the group; the **equivariance** view shows it per element, with the images.

A plain CNN with circular padding commutes with translations but not with rotations:

```python
import torch
torch.manual_seed(0)
cnn = torch.nn.Sequential(
    torch.nn.Conv2d(1, 8, 3, padding=1, padding_mode="circular"), torch.nn.ReLU(),
    torch.nn.Conv2d(8, 1, 3, padding=1, padding_mode="circular"),
)
xs = torch.randn(8, 1, 16, 16)
C4 = th.actions.rotations()
with torch.no_grad():
    plain = th.equivariance(cnn, xs, C4)
    shifts = th.equivariance(cnn, xs, th.actions.shifts(16))
th.check(not plain.equivariant, label="a plain CNN is not rotation-equivariant")
th.check(shifts.equivariant, label="it is translation-equivariant")
```

Averaging over the group, $bar f(x) = 1/abs(G) sum_g g^(-1) dot f(g dot x)$, makes any
network exactly equivariant: a group convolution in the simplest form.

```python
with torch.no_grad():
    sym = th.equivariance(th.symmetrize(cnn, C4), xs, C4)
    d4 = th.equivariance(th.symmetrize(cnn, th.actions.dihedral()), xs, th.actions.dihedral())
th.check(sym.equivariant, label="the symmetrised CNN is C₄-equivariant")
th.check(d4.equivariant, label="and averaging over D₄ handles flips too")
```

A classifier should be *invariant* instead: $f(g dot x) = f(x)$.

```python
head = torch.nn.Sequential(cnn, torch.nn.Flatten(), torch.nn.Linear(256, 3))
with torch.no_grad():
    inv = th.equivariance(th.symmetrize(head, C4, output="invariant"), xs, C4, output="invariant")
th.check(inv.equivariant, label="the averaged classifier is rotation-invariant")
```
