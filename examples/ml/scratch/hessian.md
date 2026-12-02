# The Hessian of a small network

Stochastic Lanczos quadrature estimates the whole eigenvalue density of a network's
Hessian from a few dozen Hessian–vector products, without ever forming the matrix.

```python
import torch
torch.manual_seed(1)
net = torch.nn.Sequential(torch.nn.Linear(2, 64), torch.nn.Tanh(), torch.nn.Linear(64, 1)).double()
X = torch.randn(200, 2, dtype=torch.float64)
y = (X[:, :1] * X[:, 1:]).tanh()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
trained = th.optimize(M, lr=0.05, steps=500, optimizer="adam").result
```

Open `M` and `trained` in the Hessian view: training concentrates mass near zero and pushes
a few outliers out, the "bulk and outliers" picture of Papyan (2019) and Sagun et al.
The Model view shows each layer's weight spectrum and a 2-D slice of the loss landscape.

```python
D = th.Dataset(X.numpy(), labels=(y.numpy()[:, 0] > 0).astype(int))
```
