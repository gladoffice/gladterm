---
title: Markdown sample
tags: [preview, test]
---

<!-- This comment stays hidden. -->

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo-dark.svg">
    <img src="logo.svg" width="96" alt="Sample logo">
  </picture>
</p>

<h1 align="center">Sample project</h1>

<p align="center">
  <a href="https://example.com/build"><img src="https://example.com/build.svg" alt="Build status"></a>
  <a href="#tables">Tables</a> · <a href="notes.md">Notes</a>
</p>

A paragraph with **bold**, *italic*, ***both***, ~~removed~~, `inline code`, a
[web link](https://example.com), a [relative link](notes.md#details) and
https://example.com/auto. Emoji :rocket: and a footnote[^first]. Press
<kbd>Ctrl</kbd>+<kbd>C</kbd>, H<sub>2</sub>O and x<sup>2</sup>, <mark>marked</mark> and
<u>underlined</u>.<br>A line after a break. 中文段落混排与 English text wrap together.

## Lists

- First item
  - Nested item with `code`
    - Third level
- Second item, long enough to continue on the next line of a narrow pane so that its text stays aligned

1. Step one
2. Step two
   1. Part one
   2. Part two

- [x] Finished task
- [ ] Open task

## Quotes and alerts

> A quote with **emphasis**.
>
> > A nested quote.

> [!NOTE]
> Useful information.

> [!TIP]
> Helpful advice.

> [!IMPORTANT]
> Key information.

> [!WARNING]
> Urgent information.

> [!CAUTION]
> Risks of an action.

## Code

```rust
/// Greet someone.
fn main() {
    let name = "world";
    println!("Hello, {name}!"); // A deliberately long comment that needs horizontal scrolling in most panes, right to the end.
}
```

```sh
cargo build --release
```

## Tables

| Left | Center | Right | Mixed |
|:-----|:------:|------:|-------|
| a | b | 1 | `code` |
| longer text | centered | 1,234 | **bold** and [link](#lists) |
| 中文 | 居中 | 99 | $x^2$ |

| One | Two | Three | Four | Five | Six | Seven | Eight |
|---|---|---|---|---|---|---|---|
| considerable | proportional | international | representative | characteristics | responsibilities | recommendations | acknowledgements |

## Math

Inline $e^{i\pi} + 1 = 0$ sits on the baseline, and $\frac{a}{b}$ too.

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
$$

```math
\begin{pmatrix} a & b \\ c & d \end{pmatrix}
```

$$
\unknowncommand{x}
$$

## Diagrams

```mermaid
flowchart LR
    A[Source] --> B{Preview?}
    B -->|Yes| C[Rows]
    B -->|No| D[(Editor)]
```

```mermaid
sequenceDiagram
    autonumber
    GUI->>Daemon: open session
    loop Every second
        Daemon-->>GUI: frame
    end
    Daemon--xGUI: end
```

```mermaid
flowchart LR
    A[Broken -->
```

## Pictures

![Animation](animation.gif) ![Missing picture](missing.png)

![Remote picture](https://example.com/picture.png)

<details>
<summary>More <b>details</b></summary>

Hidden text with a list:

- one
- two

</details>

---

###### The smallest heading

Unknown <custom>elements</custom> show their text, as does Vec<String>.

[^first]: The first footnote, with `code`.
