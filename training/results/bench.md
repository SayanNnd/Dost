# The benchmark of replies

Made by `training/report.py`. Models wrote the replies, three models labelled them, and a second reader decided the disputed ones. No real user said them.

## The older development replies: 456

| Model | Limit for a yes | Right | False yes | Missed yes | Time for one reply |
|---|---|---|---|---|---|
| Prism, the first question of the app | 0.75 | 328 of 456 (71.9%) | 43 of 334 (12.9%) | 1 of 122 (0.8%) | 0.09 s |
| Prism, the stricter question | 0.75 | 434 of 456 (95.2%) | 3 of 334 (0.9%) | 3 of 122 (2.5%) | 0.08 s |
| sarvam-1 + LoRA, version 1 | 0.5 | 427 of 456 (93.6%) | 3 of 334 (0.9%) | 8 of 122 (6.6%) | 0.09 s |
| sarvam-1 + LoRA, version 2 | 0.3 | 451 of 456 (98.9%) | 0 of 334 (0.0%) | 0 of 122 (0.0%) | 0.11 s |
| MuRIL, version 2 | 0.3 | 447 of 456 (98.0%) | 2 of 334 (0.6%) | 1 of 122 (0.8%) | 0.02 s |
| **The app: a yes needs Prism and MuRIL** | - | 444 of 456 (97.4%) | 0 of 334 (0.0%) | 4 of 122 (3.3%) | - |

Right, by language:

| Language | Prism, the first question of the app | Prism, the stricter question | sarvam-1 + LoRA, version 1 | sarvam-1 + LoRA, version 2 | MuRIL, version 2 |
|---|---|---|---|---|---|
| bn | 68% | 95% | 95% | 100% | 100% |
| en | 79% | 94% | 98% | 99% | 98% |
| gu | 68% | 95% | 100% | 100% | 100% |
| hi | 76% | 93% | 91% | 98% | 98% |
| kn | 64% | 100% | 95% | 100% | 100% |
| ml | 59% | 95% | 86% | 100% | 100% |
| mr | 68% | 95% | 95% | 100% | 100% |
| or | 62% | 100% | 100% | 100% | 100% |
| pa | 64% | 100% | 95% | 100% | 95% |
| ta | 68% | 100% | 91% | 95% | 95% |
| te | 64% | 100% | 91% | 100% | 95% |

## Written replies: 1450

| Model | Limit for a yes | Right | False yes | Missed yes | Time for one reply |
|---|---|---|---|---|---|
| Prism, the first question of the app | 0.75 | 950 of 1450 (65.5%) | 182 of 1126 (16.2%) | 7 of 324 (2.2%) | 0.07 s |
| Prism, the stricter question | 0.75 | 1215 of 1450 (83.8%) | 48 of 1126 (4.3%) | 14 of 324 (4.3%) | 0.08 s |
| Sarvam 105B | - | 1318 of 1450 (90.9%) | 12 of 1126 (1.1%) | 20 of 324 (6.2%) | 0.85 s |
| GLM 5.3 Flash | - | 1344 of 1450 (92.7%) | 14 of 1126 (1.2%) | 15 of 324 (4.6%) | 0.26 s |
| sarvam-1 + LoRA, version 1 | 0.5 | 1248 of 1450 (86.1%) | 27 of 1126 (2.4%) | 44 of 324 (13.6%) | 0.09 s |
| sarvam-1 + LoRA, version 2 | 0.3 | 1370 of 1450 (94.5%) | 15 of 1126 (1.3%) | 13 of 324 (4.0%) | 0.11 s |
| MuRIL, version 2 | 0.3 | 1341 of 1450 (92.5%) | 15 of 1126 (1.3%) | 23 of 324 (7.1%) | 0.02 s |
| **The app: a yes needs Prism and MuRIL** | - | 1345 of 1450 (92.8%) | 3 of 1126 (0.3%) | 30 of 324 (9.3%) | - |

Right, by language:

| Language | Prism, the first question of the app | Prism, the stricter question | Sarvam 105B | GLM 5.3 Flash | sarvam-1 + LoRA, version 1 | sarvam-1 + LoRA, version 2 | MuRIL, version 2 |
|---|---|---|---|---|---|---|---|
| bn | 64% | 85% | 93% | 95% | 89% | 96% | 94% |
| en | 71% | 82% | 93% | 92% | 87% | 94% | 92% |
| gu | 59% | 83% | 89% | 91% | 81% | 93% | 94% |
| hi | 71% | 91% | 94% | 97% | 88% | 97% | 95% |
| kn | 61% | 82% | 86% | 91% | 81% | 94% | 87% |
| ml | 51% | 70% | 91% | 86% | 82% | 90% | 88% |
| mr | 64% | 82% | 91% | 92% | 86% | 92% | 91% |
| or | 71% | 83% | 92% | 92% | 86% | 96% | 96% |
| pa | 65% | 88% | 97% | 98% | 94% | 99% | 97% |
| ta | 70% | 87% | 90% | 88% | 85% | 91% | 87% |
| te | 62% | 75% | 78% | 90% | 85% | 93% | 92% |

## Spoken replies, as Saaras heard them: 784

| Model | Limit for a yes | Right | False yes | Missed yes | Time for one reply |
|---|---|---|---|---|---|
| Prism, the first question of the app | 0.75 | 504 of 784 (64.3%) | 121 of 609 (19.9%) | 3 of 175 (1.7%) | 0.08 s |
| Prism, the stricter question | 0.75 | 646 of 784 (82.4%) | 39 of 609 (6.4%) | 6 of 175 (3.4%) | 0.07 s |
| Sarvam 105B | - | 719 of 784 (91.7%) | 4 of 609 (0.7%) | 13 of 175 (7.4%) | 0.83 s |
| GLM 5.3 Flash | - | 710 of 784 (90.6%) | 14 of 609 (2.3%) | 11 of 175 (6.3%) | 0.26 s |
| sarvam-1 + LoRA, version 1 | 0.5 | 684 of 784 (87.2%) | 11 of 609 (1.8%) | 21 of 175 (12.0%) | 0.09 s |
| sarvam-1 + LoRA, version 2 | 0.3 | 733 of 784 (93.5%) | 13 of 609 (2.1%) | 8 of 175 (4.6%) | 0.11 s |
| MuRIL, version 2 | 0.3 | 717 of 784 (91.5%) | 21 of 609 (3.4%) | 6 of 175 (3.4%) | 0.02 s |
| **The app: a yes needs Prism and MuRIL** | - | 723 of 784 (92.2%) | 10 of 609 (1.6%) | 8 of 175 (4.6%) | - |

Right, by language:

| Language | Prism, the first question of the app | Prism, the stricter question | Sarvam 105B | GLM 5.3 Flash | sarvam-1 + LoRA, version 1 | sarvam-1 + LoRA, version 2 | MuRIL, version 2 |
|---|---|---|---|---|---|---|---|
| bn | 65% | 83% | 94% | 96% | 96% | 96% | 96% |
| en | 67% | 82% | 92% | 92% | 88% | 91% | 90% |
| gu | 50% | 78% | 89% | 80% | 80% | 81% | 80% |
| hi | 68% | 91% | 91% | 94% | 93% | 97% | 97% |
| kn | 70% | 89% | 89% | 94% | 83% | 98% | 94% |
| ml | 42% | 58% | 94% | 81% | 85% | 88% | 71% |
| mr | 61% | 81% | 91% | 85% | 81% | 89% | 91% |
| or | 67% | 80% | 93% | 85% | 84% | 96% | 96% |
| pa | 65% | 85% | 96% | 95% | 95% | 98% | 96% |
| ta | 71% | 90% | 92% | 96% | 84% | 96% | 94% |
| te | 68% | 75% | 88% | 89% | 80% | 96% | 91% |
