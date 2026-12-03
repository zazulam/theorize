---
theorize: 1
---
# Rings and fields

Ordinary numbers have **two** operations, $+$ and $\times$. A group only has one. A
**ring** keeps both, and a **field** is a ring where you can also divide. Clock arithmetic
gives the first examples, and they behave in surprising ways.

## Two operations on a clock

On a clock with $n$ hours you can multiply as well as add: $5 \times 7 = 35 \equiv 11
\pmod{12}$. The numbers $0, \ldots, n - 1$ with $+$ and $\times$ modulo $n$ form the
ring $\mathbb{Z}/n$ (Theorize: `Zmod(n)`).

A **ring** is a set with $+$ and $\times$ such that:

- with $+$ it is an abelian group (identity $0$);
- $\times$ is associative and has an identity $1$;
- the two are linked by the **distributive law** $a(b + c) = ab + ac$.

Here are the addition and multiplication tables of $\mathbb{Z}/6$. The addition table is
the group $\mathbb{Z}_6$ again. Look at the multiplication table: the row of $5$ has every
number once, but the row of $2$ only has $0, 2, 4$.

```th
R6 = Zmod(6)
check order(R6) == 6 "Z/6 has 6 elements"
check mod(5 * 5, 6) == 1 "5 × 5 = 25 ≡ 1, so 5 has an inverse: itself"
check mod(2 * 3, 6) == 0 "2 × 3 = 6 ≡ 0, though neither is 0"
```

::: view {of="R6" kind="table" height=300}
op: add
:::

::: view {of="R6" kind="table" height=300}
:::

## Units and zero divisors

An element $a$ is a **unit** if it has a multiplicative inverse: some $b$ with
$ab \equiv 1$. In $\mathbb{Z}/n$:

> $a$ is a unit exactly when $\gcd(a, n) = 1$.

So $\mathbb{Z}/n$ has $\varphi(n)$ units (Euler's phi function from lesson 3). The units
form a group under $\times$, written $(\mathbb{Z}/n)^\times$.

If $\gcd(a, n) = d > 1$, then $a \cdot (n/d) \equiv 0$ though neither factor is 0: $a$
is a **zero divisor**. In $\mathbb{Z}/6$: $2 \cdot 3 \equiv 0$, $3 \cdot 4 \equiv 0$.

```th
R12 = Zmod(12)
check units(R12) == phi(12) "the units of Z/12 are 1, 5, 7, 11"
check mod(7 * 7, 12) == 1 "7 is its own inverse"
check mod(4 * 3, 12) == 0 "4 is a zero divisor"
check unitgroup(R12) == identify(V4) "(Z/12)ˣ ≅ V₄: each unit squares to 1"
```

## Fields

A **field** is a ring where every non-zero element is a unit: you can divide by anything
except 0. The rationals and the real numbers are fields. Among the clocks:

> $\mathbb{Z}/n$ is a field exactly when $n$ is prime.

If $n = p$ is prime, every $a$ from 1 to $p - 1$ has $\gcd(a, p) = 1$. If $n = ab$ isn't
prime, $a$ is a zero divisor and can't have an inverse.

```th
R7 = Zmod(7)
check units(R7) == 6 "in Z/7 all 6 non-zero elements are units"
check isprime(7) "7 is prime"
check units(Zmod(9)) == 6 "Z/9 is not a field: 3 and 6 aren't units"
```

The field with $p$ elements is called $\mathbb{F}_p$ or $GF(p)$ ("Galois field"). There
are also fields with $p^k$ elements, but $GF(4)$ is **not** $\mathbb{Z}/4$: it is built
differently, from polynomials.

```th
F4 = GF(4)
check order(F4) == 4 "GF(4) has 4 elements"
check units(F4) == 3 "all 3 non-zero ones are units"
check units(Zmod(4)) == 2 "while Z/4 has only 2 units: 2 × 2 ≡ 0"
```

The multiplicative group of a finite field is always **cyclic**. For $\mathbb{Z}/7$, the
powers of $3$ are $3, 2, 6, 4, 5, 1$: every unit.

```th
check unitgroup(R7) == identify(Z(6)) "(Z/7)ˣ ≅ Z₆"
check mod(3^3, 7) == 6 "3³ = 27 ≡ 6, so 3 has order 6, not 3"
check mod(3^2, 7) == 2 "3² = 9 ≡ 2, so 3 has order 6, not 2"
```

## Fermat's little theorem

Combine Lagrange's theorem with the unit group. $(\mathbb{Z}/p)^\times$ has $p - 1$
elements, so the order of any unit divides $p - 1$, and:

> **Fermat's little theorem.** If $p$ is prime and $p$ doesn't divide $a$, then
> $a^{p-1} \equiv 1 \pmod p$.

More generally (**Euler's theorem**): if $\gcd(a, n) = 1$ then $a^{\varphi(n)} \equiv 1
\pmod n$.

```th
check mod(3^6, 7) == 1 "3⁶ ≡ 1 mod 7"
check mod(2^10, 11) == 1 "2¹⁰ = 1024 ≡ 1 mod 11"
check mod(7^phi(20), 20) == 1 "7⁸ ≡ 1 mod 20"
```

This turns huge powers into small ones. For example, $2^{1000} \bmod 7$: since
$2^6 \equiv 1$ and $1000 = 6 \times 166 + 4$, it is $2^4 = 16 \equiv 2$. (This is the
arithmetic behind RSA encryption.)

::: exercise {#units20 title="Counting units"}
How many units does $\mathbb{Z}/20$ have? Store the number as `u20`.
:::

```th {answer=units20}
u20 = ???
```

```th {check=units20 hide=code}
check u20 == units(Zmod(20)) "the number of units of Z/20"
```

::: hint
Count the numbers from 1 to 19 with no factor 2 or 5.
:::

::: solution
$1, 3, 7, 9, 11, 13, 17, 19$: 8 units, which is $\varphi(20)$.

```th
u20 = 8
```
:::

::: exercise {#inv3 title="Dividing by 3"}
Find the inverse of $3$ in $\mathbb{Z}/7$: the number `inv3` between 1 and 6 with
$3 \cdot \text{inv3} \equiv 1 \pmod 7$.
:::

```th {answer=inv3}
inv3 = ???
```

```th {check=inv3 hide=code}
check mod(3 * inv3, 7) == 1 "3 × inv3 ≡ 1 mod 7"
check inv3 >= 1 "inv3 is at least 1"
check inv3 <= 6 "inv3 is at most 6"
```

::: hint
Try $3 \times 1, 3 \times 2, \ldots$ modulo 7 until you get 1.
:::

::: solution
$3 \times 5 = 15 = 2 \times 7 + 1 \equiv 1$. So $3^{-1} = 5$ in $\mathbb{Z}/7$, and
"dividing by 3" there means multiplying by 5.

```th
inv3 = 5
```
:::

::: exercise {#zerodiv title="Zero divisors"}
Find two numbers `zd1` and `zd2`, each between 1 and 14, whose product is $0$ in
$\mathbb{Z}/15$.
:::

```th {answer=zerodiv}
zd1 = ???
zd2 = ???
```

```th {check=zerodiv hide=code}
check mod(zd1 * zd2, 15) == 0 "zd1 × zd2 ≡ 0 mod 15"
check mod(zd1, 15) != 0 "zd1 is not 0"
check mod(zd2, 15) != 0 "zd2 is not 0"
```

::: hint
$15 = 3 \times 5$.
:::

::: solution
$3 \times 5 = 15 \equiv 0$. Others work too, such as $6 \times 5 = 30$ or
$9 \times 10 = 90$.

```th
zd1 = 3
zd2 = 5
```
:::

::: exercise {#fermat title="A huge power"}
Use Fermat's little theorem to find $3^{100} \bmod 7$. Store it as `pow100`.
:::

```th {answer=fermat}
pow100 = ???
```

```th {check=fermat hide=code}
check pow100 == mod(3^(100 - 6*16), 7) "3¹⁰⁰ mod 7"
```

::: hint
$3^6 \equiv 1 \pmod 7$. Write $100 = 6q + \text{remainder}$.
:::

::: solution
$100 = 6 \times 16 + 4$, so $3^{100} = (3^6)^{16} \cdot 3^4 \equiv 1^{16} \cdot 81$, and
$81 = 11 \times 7 + 4$. So $3^{100} \equiv 4 \pmod 7$.

```th
pow100 = 4
```
:::

::: exercise {#unitgroup15 title="A unit group that isn't cyclic"}
$(\mathbb{Z}/15)^\times$ has $\varphi(15) = 8$ elements. Which group is it? Store a group
`U15` with `identify(U15) == unitgroup(Zmod(15))`, choosing from `Z(8)`,
`Z(2) × Z(4)` and `Z(2) × Z(2) × Z(2)`.
:::

```th {answer=unitgroup15}
U15 = ???
```

```th {check=unitgroup15 hide=code}
check order(U15) == phi(15) "U15 has φ(15) elements"
check identify(U15) == unitgroup(Zmod(15)) "U15 ≅ (Z/15)ˣ"
```

::: hint
The units are $1, 2, 4, 7, 8, 11, 13, 14$. Find the order of each under multiplication
mod 15. What is the largest?
:::

::: hint
$2^4 = 16 \equiv 1$, and $14 \equiv -1$ squares to 1.
:::

::: solution
The orders: $1$ has order 1; $4, 11, 14$ have order 2 ($4^2 = 16$, $11^2 = 121$,
$14^2 = 196$ are all $\equiv 1$); $2, 7, 8, 13$ have order 4. No element has order 8, so
it isn't $\mathbb{Z}_8$; some have order 4, so it isn't $\mathbb{Z}_2^3$. It is
$\mathbb{Z}_2 \times \mathbb{Z}_4$. (By the Chinese remainder theorem,
$(\mathbb{Z}/15)^\times \cong (\mathbb{Z}/3)^\times \times (\mathbb{Z}/5)^\times
\cong \mathbb{Z}_2 \times \mathbb{Z}_4$.)

```th
U15 = Z(2) × Z(4)
```
:::
