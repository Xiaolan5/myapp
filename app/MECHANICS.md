# Recovered business mechanics

The Dart AOT snapshot was recovered with a Dart 2.19.6 AOT object-pool dumper
and disassembler. Symbol names below come from `blutter` output for the arm64
`libapp.so`.

## Verified function map

| Function | Address | Evidence |
| --- | --- | --- |
| StoreModel::StoreModel.fromJson | `0x58ee1c` | parses `2digits_price`, `4digits_price`, `rate` |
| StoreModel::toJson | `0x409c54` | emits the same store fields |
| EventModel::EventModel.fromJson | `0x5a49c4` | parses event goals and limits |
| EventModel::toJson | `0x5a3908` | emits event goals and limits |
| EventController::calculateUserWinning | `0x644f9c` | compares order numbers with event goals |
| EventController::saveWinnings | `0x6443a0` | persists the calculated balance |
| SummaryController::makeDetailsData | `0x5908d4` | totals sales, winnings, commissions |
| StoreCommission::build | `0x59dbb8` | shows store and seller commission |
| DatabaseService::getLimitNumber | `0x5ea0f8` | reads per-store limits from Firestore |
| DatabaseService::updateLimitNumber | `0x68e080` | updates per-store limits |
| DatabaseService::redeemOrder | `0x64059c` | marks an order as redeemed |

## Recovered defaults

| Rule | Value | Source |
| --- | --- | --- |
| Two-digit ticket price | 1.00 when absent | StoreModel::fromJson `0x58ee1c` fallback `1.0` |
| Four-digit ticket price | 1.00 when absent | StoreModel::fromJson `0x58ee1c` fallback `1.0` |
| Store commission rate | 0.5 when absent | StoreModel::fromJson `0x58ee1c` fallback `0.5` |
| Two-digit quantity limit | 4000 when absent | EventModel::fromJson `0x5a49c4` fallback `0xfa0` |
| Four-digit quantity limit | 40 when absent | EventModel::fromJson `0x5a49c4` fallback `0x28` |

The app now uses these recovered defaults instead of the earlier guessed
values. In the original, Firebase/Firestore values override these fallbacks.

## Recovered formulas

- Order cost is ticket quantity times the active two-digit or four-digit price.
- Store commission is the sum of the two-digit and four-digit order totals
  multiplied by `StoreModel.rate`; the UI then subtracts it from total
  commission to show seller commission (`StoreCommission::build`).
- Winning is goal-based, not a fixed multiplier. EventModel stores the goals:
  `goal1`, `goal2`, `goal3` for the four-digit game and `goal1_two`,
  `goal2_two`, `goal3_two` for the two-digit game. `calculateUserWinning`
  compares each order number to those goals and accumulates the result into a
  `plus`, `minus`, `winning`, and `commission` record.
- Redemption is a one-way flag: `DatabaseService::redeemOrder` marks the order
  redeemed and the summary moves it from unredeemed to redeemed totals.

## Remaining limits

The AOT dump restores symbols and assembly but not the original Dart source
text. Therefore exact prize payout amounts remain data-driven from the
Firestore documents; the rebuilt desktop app keeps them editable rather than
claiming a fixed multiplier that is not in the binary.

## Current prize rules

The desktop app now follows the ordinary game rules supplied by the owner.

- Chance (two digits, 00-99): compare the last two digits of the three drawn
  four-digit numbers, in exact order. Per 0.25 balboa the prizes are 14, 3, 2;
  the app stores the per-1-balboa values 56, 12, 8 and multiplies by ticket
  price.
- Billete (four digits, 0000-9999): compare the full number and position
  against each drawn number. First place pays 2000 full, 50 for front or back
  3, 3 for front or back 2, and 1 for the last digit. Second place pays 600,
  20, 2. Third place pays 300, 10, 1.
