# Data Licenses

Every dataset used to train, evaluate or benchmark a MathForge model is listed here **before** it is used. Trained weights are published openly, so a dataset may be used for **training** only if its license allows redistributing models trained on it. Datasets that don't allow that may be used for **benchmarking only**.

Status values: `unreviewed` → `under review` → `approved: training` / `approved: benchmark only` / `rejected`.

| Dataset | Kind | Source URL | License (as stated by source) | Weights redistributable? | Attribution required | Status | Reviewed by / date |
|---------|------|------------|-------------------------------|--------------------------|----------------------|--------|--------------------|
| CROHME (2011–2019, 2023) | Online handwritten math | _to fill_ | _to verify_ | _to verify_ | _to verify_ | unreviewed | |
| MathWriting (Google, 2024) | Online handwritten math | _to fill_ | _to verify_ | _to verify_ | _to verify_ | unreviewed | |
| HME100K | Offline handwritten math (images) | _to fill_ | _to verify_ | _to verify_ | _to verify_ | unreviewed | |
| Aida Calculus Math Handwriting | Synthetic handwritten math | _to fill_ | _to verify_ | _to verify_ | _to verify_ | unreviewed | |
| im2latex-style printed corpora | Printed math | _to fill_ | _to verify_ | _to verify_ | _to verify_ | unreviewed | |
| **MathForge engineering benchmark v0** | Online handwritten math, engineering notation | this repo (planned) | CC BY 4.0 (ours) | yes | yes | planned (spike S5) | |
| **MathForge community donations** | Online handwritten math | in-app / web data drive (planned) | CC0 or CC BY 4.0, explicit consent | yes | per donor choice | planned (spike S5) | |

## Rules

1. No dataset is downloaded into the training pipeline until its row says `approved`.
2. Unclear licenses go to an open-source legal clinic; record the answer here.
3. Each released model ships with a model card listing every dataset from this table that it was trained on.
4. Raw data is never committed to this repository (`/ml/hwr/data/` is git-ignored).
