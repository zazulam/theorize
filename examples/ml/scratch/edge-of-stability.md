# Edge of stability

Full-batch gradient descent with step size $eta$ can only be stable where the loss's
sharpness (the top eigenvalue $lambda_max$ of its Hessian) is below $2/eta$. On a quadratic
it diverges the moment $lambda_max > 2/eta$. On a neural network something stranger
happens (Cohen et al., 2021): sharpness *rises* during training until it reaches $2/eta$,
then hovers there while the loss keeps falling, non-monotonically.

```python
import torch
torch.manual_seed(0)
X = torch.linspace(-2, 2, 64, dtype=torch.float64)[:, None]
y = torch.sin(2 * X) + 0.3 * torch.cos(5 * X)
net = torch.nn.Sequential(
    torch.nn.Linear(1, 32), torch.nn.Tanh(),
    torch.nn.Linear(32, 32), torch.nn.Tanh(),
    torch.nn.Linear(32, 1),
).double()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
```

Move $eta$ and watch the sharpness curve meet the dashed $2/eta$ line in the optimizer lab.

```python
lr = th.param("lr", 0.1, 0.02, 0.2, log=True)
run = th.optimize(M, lr=float(lr), steps=2000, sharpness_every=50)
late = [s for st, s in zip(run.history["sharpness_step"], run.history["sharpness"]) if st >= 1000]
th.check.approx(max(late), 2 / float(lr), tol=0.15, label="sharpness ≈ 2/η")
```

The same threshold, exactly, on a quadratic: $lambda_max = 10$, so GD diverges above $eta = 0.2$.

```python
q = th.Function(lambda x, y: 0.5 * (x**2 + 10 * y**2))
calm = th.optimize(q, x0=(1.0, 1.0), lr=0.19, steps=100)
wild = th.optimize(q, x0=(1.0, 1.0), lr=0.21, steps=100)
th.check(not calm.diverged and wild.diverged, "GD diverges just above 2/λ_max")
```
