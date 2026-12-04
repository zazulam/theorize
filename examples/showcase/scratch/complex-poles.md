---
id: doc_01M8ZA5YPPGBG1FGHA125J9D7F
theorize: 1
---
# Zeros and poles

Domain colouring shows a complex function at every point of the plane: the hue is the
argument and the brightness the modulus. Each zero is a point where every colour meets
once, counter-clockwise, and each pole is the same with the colours reversed. Drag $c$ to
move the two poles of $f$ past the cube roots of unity.

```th {#c_01M8ZA5YPPNBGMDTX7RGQH0ZEX}
c = param(-0.8, -1.2, 1.2)
f(z) = (z^3 - 1)/(z^2 - c)
check f(1) ~= 0 "z = 1 is a zero"
check f(exp(2*pi*i/3)) ~= 0 "so is a primitive cube root of unity"
```
