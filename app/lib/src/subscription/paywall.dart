import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../about.dart';
import '../notice.dart';
import '../ui/theme.dart';
import 'entitlement.dart';
import 'store.dart';

/// The one gate before anything that creates or changes a record: `true` when it may go
/// ahead. On an iPhone without a subscription it shows [showPaywall] instead, and goes ahead
/// only if they subscribe there. Exports, PDFs and sync never ask: the records are theirs.
/// Waits briefly for StoreKit's first answer, so the first ask after launch (the welcome
/// pages' offer) sees the real entitlement; a slow or failing store still lets them write.
Future<bool> requireWrite(BuildContext context) async {
  final container = ProviderScope.containerOf(context, listen: false);
  if (!container.read(storeProvider).sells) return true;
  final Entitlement entitlement;
  try {
    entitlement = await container
        .read(entitlementProvider.future)
        .timeout(const Duration(seconds: 3));
  } catch (_) {
    return true;
  }
  if (entitlement.active) return true;
  if (!context.mounted) return false;
  return showPaywall(context);
}

/// The restore running now, which a second tap joins rather than asking for the Apple ID again
Future<Entitlement>? _restoring;

/// Fetch what this Apple ID bought (a reinstall, a new iPhone) and say what was found. `true`
/// when it holds a subscription.
Future<bool> restorePurchases(BuildContext context) async {
  final container = ProviderScope.containerOf(context, listen: false);
  final running = _restoring ??= container.read(storeProvider).restore();
  try {
    final restored = await running;
    container.read(entitlementProvider.notifier).show(restored);
    if (context.mounted) {
      notify(
        context,
        restored.active
            ? 'Subscription restored'
            : 'No subscription found for this Apple ID',
      );
    }
    return restored.active;
  } on PlatformException catch (error) {
    if (context.mounted) {
      notify(context, error.message ?? error.code, error: true);
    }
    return false;
  } finally {
    if (identical(_restoring, running)) _restoring = null;
  }
}

/// The code sheet open now, which a second tap joins rather than opening another
Future<void>? _redeeming;

/// The App Store's offer code sheet, then what this Apple ID now holds. `true` once a code
/// gave a subscription. A code redeemed later (the older sheet returns at once) still arrives
/// through the store's changes, so "nothing yet" says nothing.
Future<bool> redeemCode(BuildContext context) async {
  final container = ProviderScope.containerOf(context, listen: false);
  final store = container.read(storeProvider);
  final before = container.read(entitlementProvider).value;
  final running = _redeeming ??= store.redeemCode();
  try {
    await running;
    final now = await store.entitlement();
    if (!now.active) return false;
    container.read(entitlementProvider.notifier).show(now);
    // Someone already subscribed may close the sheet without a code: claim nothing then
    if (before?.active != true && context.mounted) {
      notify(context, 'Code redeemed: compter is unlocked');
    }
    return true;
  } on PlatformException catch (error) {
    if (context.mounted) {
      notify(context, error.message ?? error.code, error: true);
    }
    return false;
  } finally {
    if (identical(_redeeming, running)) _redeeming = null;
  }
}

/// The plans, each with its price and any free period, plus restore. `true` when it closes
/// with a subscription.
Future<bool> showPaywall(BuildContext context) async {
  final subscribed = await showModalBottomSheet<bool>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    useRootNavigator: true,
    builder: (_) => const Paywall(),
  );
  return subscribed ?? false;
}

class Paywall extends ConsumerStatefulWidget {
  const Paywall({super.key});

  @override
  ConsumerState<Paywall> createState() => _PaywallState();
}

class _PaywallState extends ConsumerState<Paywall> {
  late Future<List<Plan>> _plans = _loadPlans();

  /// The plans, logging why there are none: the paywall can only say the store can't be
  /// reached, but a misconfigured product shows up in the log
  Future<List<Plan>> _loadPlans() async {
    try {
      return await ref.read(storeProvider).plans();
    } catch (error) {
      debugPrint('compter: no plans from the App Store: $error');
      rethrow;
    }
  }

  /// While a purchase or restore is with the App Store, which shows its own sheet
  var _busy = false;

  /// Set once the sheet has been popped, so a subscription arriving through the store's
  /// changes and one returned by a tap don't pop it twice
  var _closed = false;

  void _close(bool subscribed) {
    if (_closed) return;
    _closed = true;
    Navigator.pop(context, subscribed);
  }

  Future<void> _buy(Plan plan) async {
    setState(() => _busy = true);
    try {
      final purchase = await ref.read(storeProvider).purchase(plan.id);
      if (!mounted) return;
      final bought = purchase.entitlement;
      if (bought != null) {
        ref.read(entitlementProvider.notifier).show(bought);
        if (bought.active) _close(true);
      } else if (purchase.pending) {
        // The approval comes through the store's changes, whenever the parent answers
        notify(
          context,
          'Asked for approval. compter unlocks once it’s approved.',
        );
        _close(false);
      }
    } on PlatformException catch (error) {
      if (mounted) notify(context, error.message ?? error.code, error: true);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _restore() async {
    setState(() => _busy = true);
    final restored = await restorePurchases(context);
    if (!mounted) return;
    setState(() => _busy = false);
    if (restored) _close(true);
  }

  Future<void> _redeem() async {
    setState(() => _busy = true);
    final redeemed = await redeemCode(context);
    if (!mounted) return;
    setState(() => _busy = false);
    if (redeemed) _close(true);
  }

  Future<void> _open(String url) async {
    try {
      await ref.read(storefrontProvider).open(Uri.parse(url));
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    // A code redeemed after its sheet returned, or an Ask to Buy approved while this is open,
    // arrives through the store's changes
    ref.listen(entitlementProvider, (_, next) {
      if (next.value?.active ?? false) _close(true);
    });
    final theme = Theme.of(context);
    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(gutter),
        child: FutureBuilder<List<Plan>>(
          future: _plans,
          builder: (context, snapshot) {
            final plans = snapshot.data ?? const <Plan>[];
            final free = plans.map((p) => p.freePeriod).nonNulls.firstOrNull;
            return Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  free == null
                      ? 'Subscribe to compter'
                      : 'Start your ${freePeriodLabel(free)}',
                  style: theme.textTheme.headlineSmall,
                ),
                const SizedBox(height: 8),
                Text(
                  'Issue invoices, record payments and expenses, and file your returns. '
                  'Without a subscription you can still open, share and export everything '
                  'you already have.',
                  style: theme.textTheme.bodyMedium,
                ),
                const SizedBox(height: sectionGap),
                if (snapshot.connectionState != ConnectionState.done)
                  const Center(child: CircularProgressIndicator())
                else if (plans.isEmpty) ...[
                  const Text(
                    'The App Store can’t be reached. Try again when online.',
                  ),
                  const SizedBox(height: 8),
                  OutlinedButton(
                    onPressed: () => setState(() {
                      _plans = _loadPlans();
                    }),
                    child: const Text('Try again'),
                  ),
                  const SizedBox(height: 12),
                ] else
                  for (final plan in plans)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 12),
                      child: FilledButton(
                        onPressed: _busy ? null : () => _buy(plan),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: 8),
                          child: Text(
                            _offer(plan),
                            textAlign: TextAlign.center,
                          ),
                        ),
                      ),
                    ),
                Text(
                  'Payment is charged to your Apple ID when the free period ends, or at '
                  'purchase without one. The subscription renews automatically unless '
                  'cancelled at least 24 hours before the end of the period, in your '
                  'Apple ID’s subscription settings.',
                  style: theme.textTheme.bodySmall?.copyWith(
                    color: theme.colorScheme.onSurfaceVariant,
                  ),
                ),
                const SizedBox(height: 8),
                Wrap(
                  alignment: WrapAlignment.center,
                  children: [
                    TextButton(
                      onPressed: _busy ? null : _restore,
                      child: const Text('Restore purchases'),
                    ),
                    TextButton(
                      onPressed: _busy ? null : _redeem,
                      child: const Text('Redeem code'),
                    ),
                    TextButton(
                      onPressed: () => _open(termsUrl),
                      child: const Text('Terms'),
                    ),
                    TextButton(
                      onPressed: () => _open(privacyUrl),
                      child: const Text('Privacy'),
                    ),
                    TextButton(
                      onPressed: () => _close(false),
                      child: const Text('Not now'),
                    ),
                  ],
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}

/// `Free month, then ₹299.00 a month`, or the price alone without a free period
String _offer(Plan plan) {
  final price = '${plan.price} a ${plan.period}';
  final free = plan.freePeriod;
  if (free == null) return price;
  return '${_capitalised(freePeriodLabel(free))}, then $price';
}

/// A free [period] as StoreKit's bridge words it: `month` is a `free month`, `2 weeks` are
/// `2 free weeks`
String freePeriodLabel(String period) {
  final words = period.split(' ');
  return words.length == 2 ? '${words[0]} free ${words[1]}' : 'free $period';
}

String _capitalised(String text) =>
    text.isEmpty ? text : text[0].toUpperCase() + text.substring(1);

/// How Settings says where the subscription stands
String describeEntitlement(Entitlement entitlement) {
  if (!entitlement.active) return 'Read-only: subscribe to make changes';
  final ends = entitlement.expiresAt;
  if (ends == null) return 'Active';
  final date = shortDate(ends);
  if (entitlement.inTrial) {
    final free = entitlement.freePeriod;
    final trial = free == null
        ? 'Free trial'
        : _capitalised(freePeriodLabel(free));
    return entitlement.willRenew
        ? '$trial, then billed on $date'
        : '$trial, ends $date';
  }
  return entitlement.willRenew ? 'Renews $date' : 'Ends $date';
}

const _months = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

/// `30 Nov 2026`
String shortDate(DateTime date) =>
    '${date.day} ${_months[date.month - 1]} ${date.year}';
