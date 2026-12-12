import 'package:flutter/material.dart';
import 'package:path/path.dart' as path;
import 'package:sqflite/sqflite.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const SanbiaoApp());
}

const Color _seed = Color(0xFF166D63);
const Color _accent = Color(0xFFE0A526);
const Color _ink = Color(0xFF173B36);
const Color _muted = Color(0xFF63706D);

class SanbiaoApp extends StatelessWidget {
  const SanbiaoApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: '三标',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(seedColor: _seed),
        scaffoldBackgroundColor: const Color(0xFFF4F7F6),
        useMaterial3: true,
        appBarTheme: const AppBarTheme(
          backgroundColor: Color(0xFFF4F7F6),
          foregroundColor: _ink,
          elevation: 0,
          centerTitle: false,
          titleTextStyle: TextStyle(
            fontSize: 22,
            fontWeight: FontWeight.w700,
            color: _ink,
          ),
        ),
        inputDecorationTheme: InputDecorationTheme(
          filled: true,
          fillColor: Colors.white,
          border: OutlineInputBorder(
            borderRadius: BorderRadius.all(Radius.circular(10)),
            borderSide: BorderSide.none,
          ),
          enabledBorder: OutlineInputBorder(
            borderRadius: BorderRadius.all(Radius.circular(10)),
            borderSide: const BorderSide(color: Color(0xFFE1E8E6)),
          ),
          focusedBorder: OutlineInputBorder(
            borderRadius: BorderRadius.all(Radius.circular(10)),
            borderSide: const BorderSide(color: _seed, width: 1.5),
          ),
        ),
      ),
      home: const AuthScreen(),
    );
  }
}

class AuthScreen extends StatefulWidget {
  const AuthScreen({super.key});

  @override
  State<AuthScreen> createState() => _AuthScreenState();
}

class _AuthScreenState extends State<AuthScreen> {
  final _username = TextEditingController();
  final _password = TextEditingController();
  bool _register = false;
  bool _busy = false;

  @override
  void dispose() {
    _username.dispose();
    _password.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final name = _username.text.trim();
    final pass = _password.text;
    if (name.isEmpty || pass.isEmpty) {
      _message('请输入账号和密码');
      return;
    }
    setState(() => _busy = true);
    if (_register) {
      final exists = await AppDatabase.userExists(name);
      if (exists) {
        if (mounted) {
          setState(() => _busy = false);
          _message('账号已存在');
        }
        return;
      }
      await AppDatabase.createUser(name, pass, '店员');
    } else {
      final ok = await AppDatabase.checkUser(name, pass);
      if (!ok) {
        if (mounted) {
          setState(() => _busy = false);
          _message('账号或密码不正确');
        }
        return;
      }
    }
    if (!mounted) return;
    await Navigator.of(context).pushReplacement(
      MaterialPageRoute(builder: (_) => HomeScreen(username: name)),
    );
  }

  void _message(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 420),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const SizedBox(height: 24),
                const Icon(Icons.storefront, size: 56, color: _seed),
                const SizedBox(height: 12),
                const Text(
                  '三标',
                  textAlign: TextAlign.center,
                  style: TextStyle(fontSize: 28, fontWeight: FontWeight.w700, color: _ink),
                ),
                const SizedBox(height: 6),
                Text(
                  _register ? '创建新账号' : '登录管理后台',
                  textAlign: TextAlign.center,
                  style: const TextStyle(color: _muted),
                ),
                const SizedBox(height: 28),
                TextField(
                  controller: _username,
                  decoration: const InputDecoration(
                    labelText: '账号',
                    prefixIcon: Icon(Icons.person_outline),
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: _password,
                  obscureText: true,
                  decoration: const InputDecoration(
                    labelText: '密码',
                    prefixIcon: Icon(Icons.lock_outline),
                  ),
                  onSubmitted: (_) => _submit(),
                ),
                const SizedBox(height: 18),
                FilledButton(
                  onPressed: _busy ? null : _submit,
                  style: FilledButton.styleFrom(
                    backgroundColor: _seed,
                    padding: const EdgeInsets.symmetric(vertical: 14),
                  ),
                  child: Text(_register ? '注册' : '登录'),
                ),
                const SizedBox(height: 8),
                TextButton(
                  onPressed: () => setState(() => _register = !_register),
                  child: Text(_register ? '已有账号？去登录' : '没有账号？去注册'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, required this.username});

  final String username;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  Database? _database;
  List<Map<String, Object?>> _orders = [];
  List<Map<String, Object?>> _users = [];
  List<Map<String, Object?>> _stores = [];
  List<Map<String, Object?>> _events = [];
  Map<String, String> _settings = {};
  int _tab = 0;
  bool _ready = false;

  final _twoNumber = TextEditingController();
  final _fourNumber = TextEditingController();
  final _quantity = TextEditingController(text: '1');
  final _twoLimit = TextEditingController();
  final _fourLimit = TextEditingController();
  final _priceTwo = TextEditingController();
  final _priceFour = TextEditingController();
  final _commission = TextEditingController();
  final _storeName = TextEditingController();
  final _storeCommission = TextEditingController();
  final _eventName = TextEditingController();
  final _newUsername = TextEditingController();
  final _newPassword = TextEditingController();
  final _oldPassword = TextEditingController();
  final _newPassword2 = TextEditingController();

  @override
  void initState() {
    super.initState();
    _openDatabase();
  }

  @override
  void dispose() {
    for (final c in [
      _twoNumber,
      _fourNumber,
      _quantity,
      _twoLimit,
      _fourLimit,
      _priceTwo,
      _priceFour,
      _commission,
      _storeName,
      _storeCommission,
      _eventName,
      _newUsername,
      _newPassword,
      _oldPassword,
      _newPassword2,
    ]) {
      c.dispose();
    }
    _database?.close();
    super.dispose();
  }

  Future<void> _openDatabase() async {
    final database = await AppDatabase.instance;
    _database = database;
    await _load();
    if (mounted) {
      setState(() {
        _priceTwo.text = _settings['price_two'] ?? '1';
        _priceFour.text = _settings['price_four'] ?? '1';
        _commission.text = _settings['commission'] ?? '0.5';
        _twoLimit.text = _settings['limit_two'] ?? '4000';
        _fourLimit.text = _settings['limit_four'] ?? '40';
        _ready = true;
      });
    }
  }

  Future<void> _load() async {
    final db = _database!;
    final orders = await db.query('orders', orderBy: 'id DESC');
    final users = await db.query('users', orderBy: 'id ASC');
    final stores = await db.query('stores', orderBy: 'id ASC');
    final events = await db.query('events', orderBy: 'id ASC');
    final settingsRows = await db.query('settings');
    final map = {
      for (final row in settingsRows) row['key'] as String: row['value'] as String,
    };
    if (!mounted) return;
    setState(() {
      _orders = orders;
      _users = users;
      _stores = stores;
      _events = events;
      _settings = map;
    });
  }

  Future<void> _saveSetting(String key, String value) async {
    await _database!.insert(
      'settings',
      {'key': key, 'value': value},
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
  }

  Future<void> _addOrder({
    String twoNumber = '',
    int twoQuantity = 0,
    String fourNumber = '',
    int fourQuantity = 0,
  }) async {
    final db = _database!;
    final priceTwo = double.tryParse(_settings['price_two'] ?? '1') ?? 1;
    final priceFour = double.tryParse(_settings['price_four'] ?? '1') ?? 1;
    final total = (twoQuantity * priceTwo) + (fourQuantity * priceFour);
    await db.insert('orders', {
      'id': 'A${DateTime.now().millisecondsSinceEpoch}',
      'date': DateTime.now().toString().substring(0, 16),
      'two_number': twoNumber.isEmpty ? null : twoNumber,
      'two_quantity': twoQuantity,
      'four_number': fourNumber.isEmpty ? null : fourNumber,
      'four_quantity': fourQuantity,
      'total': total,
      'redeemed': 0,
    });
    await _load();
  }

  Future<void> _redeem(String id) async {
    await _database!.update(
      'orders',
      {'redeemed': 1},
      where: 'id = ?',
      whereArgs: [id],
    );
    await _load();
  }

  Future<void> _submitOrder() async {
    final twoNumber = _twoNumber.text.trim();
    final fourNumber = _fourNumber.text.trim();
    final quantity = int.tryParse(_quantity.text.trim()) ?? 1;
    final limitTwo = int.tryParse(_settings['limit_two'] ?? '') ?? 4000;
    final limitFour = int.tryParse(_settings['limit_four'] ?? '') ?? 40;
    if (twoNumber.length != 2 && fourNumber.length != 4) {
      _message('请输入 2 位数或 4 位数');
      return;
    }
    if (twoNumber.isNotEmpty && quantity > limitTwo) {
      _message('超过 2 位数限购 $limitTwo');
      return;
    }
    if (fourNumber.isNotEmpty && quantity > limitFour) {
      _message('超过 4 位数限购 $limitFour');
      return;
    }
    await _addOrder(
      twoNumber: twoNumber,
      twoQuantity: twoNumber.length == 2 ? quantity : 0,
      fourNumber: fourNumber,
      fourQuantity: fourNumber.length == 4 ? quantity : 0,
    );
    _twoNumber.clear();
    _fourNumber.clear();
    _quantity.text = '1';
    _message('落单已保存');
  }

  Future<void> _saveSettings() async {
    await _saveSetting('price_two', _priceTwo.text.trim().isEmpty ? '1' : _priceTwo.text.trim());
    await _saveSetting('price_four', _priceFour.text.trim().isEmpty ? '1' : _priceFour.text.trim());
    await _saveSetting('commission', _commission.text.trim().isEmpty ? '0.5' : _commission.text.trim());
    await _saveSetting('limit_two', _twoLimit.text.trim().isEmpty ? '4000' : _twoLimit.text.trim());
    await _saveSetting('limit_four', _fourLimit.text.trim().isEmpty ? '40' : _fourLimit.text.trim());
    await _load();
    _message('设置已保存');
  }

  Future<void> _addStore() async {
    final name = _storeName.text.trim();
    if (name.isEmpty) {
      _message('请输入门店名称');
      return;
    }
    final commission = double.tryParse(_storeCommission.text.trim()) ?? 0.5;
    await _database!.insert('stores', {'name': name, 'commission': commission});
    _storeName.clear();
    _storeCommission.clear();
    await _load();
    _message('门店已添加');
  }

  Future<void> _addEvent() async {
    final name = _eventName.text.trim();
    if (name.isEmpty) {
      _message('请输入活动名称');
      return;
    }
    await _database!.insert('events', {'name': name, 'status': '进行中'});
    _eventName.clear();
    await _load();
    _message('活动已添加');
  }

  Future<void> _toggleEvent(int id, String current) async {
    await _database!.update(
      'events',
      {'status': current == '进行中' ? '已锁定' : '进行中'},
      where: 'id = ?',
      whereArgs: [id],
    );
    await _load();
  }

  Future<void> _addUser() async {
    final name = _newUsername.text.trim();
    final pass = _newPassword.text;
    if (name.isEmpty || pass.isEmpty) {
      _message('请输入账号和密码');
      return;
    }
    if (await AppDatabase.userExists(name)) {
      _message('账号已存在');
      return;
    }
    await _database!.insert('users', {
      'username': name,
      'password': pass,
      'role': '店员',
      'created_at': DateTime.now().toString(),
    });
    _newUsername.clear();
    _newPassword.clear();
    await _load();
    _message('用户已添加');
  }

  Future<void> _changePassword() async {
    final oldPass = _oldPassword.text;
    final newPass = _newPassword2.text;
    final rows = await _database!.query(
      'users',
      where: 'username = ?',
      whereArgs: [widget.username],
    );
    if (rows.isEmpty || rows.first['password'] != oldPass) {
      _message('原密码不正确');
      return;
    }
    if (newPass.isEmpty) {
      _message('请输入新密码');
      return;
    }
    await _database!.update(
      'users',
      {'password': newPass},
      where: 'username = ?',
      whereArgs: [widget.username],
    );
    _oldPassword.clear();
    _newPassword2.clear();
    _message('密码已修改');
  }

  void _message(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  void _logout() {
    Navigator.of(context).pushReplacement(
      MaterialPageRoute(builder: (_) => const AuthScreen()),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('三标'),
        actions: [
          Padding(
            padding: const EdgeInsets.only(right: 16),
            child: Center(
              child: Text(
                widget.username,
                style: const TextStyle(color: _muted, fontWeight: FontWeight.w600),
              ),
            ),
          ),
        ],
      ),
      body: !_ready
          ? const Center(child: CircularProgressIndicator())
          : IndexedStack(
              index: _tab,
              children: [
                _dashboardPage(),
                _orderPage(),
                _recordsPage(),
                _redeemPage(),
                _profilePage(),
              ],
            ),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: (index) => setState(() => _tab = index),
        backgroundColor: Colors.white,
        indicatorColor: _seed.withValues(alpha: 0.12),
        destinations: const [
          NavigationDestination(icon: Icon(Icons.dashboard_outlined), selectedIcon: Icon(Icons.dashboard), label: '首页'),
          NavigationDestination(icon: Icon(Icons.add_card_outlined), selectedIcon: Icon(Icons.add_card), label: '落单'),
          NavigationDestination(icon: Icon(Icons.receipt_long_outlined), selectedIcon: Icon(Icons.receipt_long), label: '订单'),
          NavigationDestination(icon: Icon(Icons.confirmation_number_outlined), selectedIcon: Icon(Icons.confirmation_number), label: '兑奖'),
          NavigationDestination(icon: Icon(Icons.person_outline), selectedIcon: Icon(Icons.person), label: '我的'),
        ],
      ),
    );
  }

  Widget _card({required Widget child, EdgeInsets padding = const EdgeInsets.all(14)}) {
    return Container(
      width: double.infinity,
      padding: padding,
      decoration: BoxDecoration(
        color: Colors.white,
        borderRadius: BorderRadius.circular(12),
      ),
      child: child,
    );
  }

  Widget _dashboardPage() {
    final sales = _orders.fold<double>(
      0,
      (sum, order) => sum + ((order['total'] as num?)?.toDouble() ?? 0),
    );
    final commissionRate = double.tryParse(_settings['commission'] ?? '0.5') ?? 0.5;
    final commission = sales * commissionRate / 100;
    final pending = _orders.where((order) => order['redeemed'] != 1).length;
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [
        Container(
          padding: const EdgeInsets.all(18),
          decoration: BoxDecoration(
            color: _seed,
            borderRadius: BorderRadius.circular(12),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Row(
                children: [
                  Icon(Icons.account_balance_wallet_outlined, color: Colors.white70),
                  SizedBox(width: 8),
                  Text('营业总额', style: TextStyle(color: Colors.white70, fontSize: 13)),
                ],
              ),
              const SizedBox(height: 10),
              Text(
                '\$${sales.toStringAsFixed(2)}',
                style: const TextStyle(color: Colors.white, fontSize: 30, fontWeight: FontWeight.w700),
              ),
              const SizedBox(height: 8),
              Text(
                '门店佣金 \$${commission.toStringAsFixed(2)} · $commissionRate%',
                style: const TextStyle(color: Colors.white70, fontSize: 13),
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        Row(
          children: [
            Expanded(child: _metricTile('落单数量', '${_orders.length} 单', Icons.receipt_long)),
            const SizedBox(width: 12),
            Expanded(child: _metricTile('待兑奖', '$pending 笔', Icons.confirmation_number_outlined)),
          ],
        ),
        const SizedBox(height: 18),
        Text('最近落单', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        _card(
          padding: EdgeInsets.zero,
          child: _orders.isEmpty
              ? const Padding(
                  padding: EdgeInsets.all(20),
                  child: Center(child: Text('还没有落单', style: TextStyle(color: _muted))),
                )
              : Column(
                  children: [
                    for (final order in _orders.take(8)) _orderTile(order),
                  ],
                ),
        ),
      ],
    );
  }

  Widget _metricTile(String label, String value, IconData icon) {
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: Colors.white,
        borderRadius: BorderRadius.circular(12),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(icon, color: _seed, size: 20),
          const SizedBox(height: 8),
          Text(value, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w700, color: _ink)),
          const SizedBox(height: 2),
          Text(label, style: const TextStyle(color: _muted, fontSize: 12)),
        ],
      ),
    );
  }

  Widget _orderTile(Map<String, Object?> order) {
    final redeemed = order['redeemed'] == 1;
    return ListTile(
      leading: CircleAvatar(
        backgroundColor: redeemed ? const Color(0xFFFFF4DC) : const Color(0xFFE4F2EF),
        child: Icon(
          redeemed ? Icons.check_circle_outline : Icons.receipt_long,
          color: redeemed ? _accent : _seed,
          size: 20,
        ),
      ),
      title: Text(order['id'].toString()),
      subtitle: Text(
        '2位数 ${order['two_quantity']} · 4位数 ${order['four_quantity']}',
        style: const TextStyle(color: _muted, fontSize: 12),
      ),
      trailing: Text(
        '\$${((order['total'] as num?)?.toDouble() ?? 0).toStringAsFixed(2)}',
        style: const TextStyle(fontWeight: FontWeight.w700),
      ),
    );
  }

  Widget _orderPage() {
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [
        _card(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text('录入号码', style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 14),
              TextField(
                controller: _twoNumber,
                keyboardType: TextInputType.number,
                maxLength: 2,
                decoration: const InputDecoration(
                  labelText: '2 位数号码',
                  counterText: '',
                  prefixIcon: Icon(Icons.looks_two_outlined),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                controller: _fourNumber,
                keyboardType: TextInputType.number,
                maxLength: 4,
                decoration: const InputDecoration(
                  labelText: '4 位数号码',
                  counterText: '',
                  prefixIcon: Icon(Icons.looks_4_outlined),
                ),
              ),
              const SizedBox(height: 12),
              TextField(
                controller: _quantity,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: '数量',
                  suffixText: '注',
                  prefixIcon: Icon(Icons.numbers_outlined),
                ),
              ),
              const SizedBox(height: 16),
              SizedBox(
                width: double.infinity,
                child: FilledButton.icon(
                  onPressed: _submitOrder,
                  icon: const Icon(Icons.save_outlined),
                  label: const Text('保存落单'),
                  style: FilledButton.styleFrom(
                    backgroundColor: _seed,
                    padding: const EdgeInsets.symmetric(vertical: 14),
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _recordsPage() {
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [
        Text('订单记录', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        if (_orders.isEmpty)
          _card(child: const Center(child: Text('暂无订单', style: TextStyle(color: _muted))))
        else
          _card(
            padding: EdgeInsets.zero,
            child: Column(children: [for (final order in _orders) _orderTile(order)]),
          ),
      ],
    );
  }

  Widget _redeemPage() {
    final pending = _orders.where((order) => order['redeemed'] != 1).toList();
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [
        Text('待兑奖订单', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        if (pending.isEmpty)
          _card(child: const Center(child: Text('当前没有待兑奖订单', style: TextStyle(color: _muted))))
        else
          for (final order in pending)
            _card(
              padding: EdgeInsets.zero,
              child: ListTile(
                leading: const CircleAvatar(
                  backgroundColor: Color(0xFFFFF4DC),
                  child: Icon(Icons.confirmation_number_outlined, color: _accent, size: 20),
                ),
                title: Text(order['id'].toString()),
                subtitle: Text(
                  '2位数 ${order['two_quantity']} · 4位数 ${order['four_quantity']}',
                  style: const TextStyle(color: _muted, fontSize: 12),
                ),
                trailing: FilledButton.tonal(
                  onPressed: () => _redeem(order['id'].toString()),
                  style: FilledButton.styleFrom(
                    backgroundColor: const Color(0xFFFFF4DC),
                    foregroundColor: const Color(0xFF8A5A00),
                  ),
                  child: const Text('确认兑奖'),
                ),
              ),
            ),
      ],
    );
  }

  Widget _profilePage() {
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [
        _card(
          child: Row(
            children: [
              const CircleAvatar(backgroundColor: Color(0xFFE4F2EF), child: Icon(Icons.person, color: _seed)),
              const SizedBox(width: 12),
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(widget.username, style: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700, color: _ink)),
                  Text('管理员后台', style: const TextStyle(color: _muted, fontSize: 12)),
                ],
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        Text('门店管理', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        _card(
          child: Column(
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _storeName,
                      decoration: const InputDecoration(labelText: '门店名称', isDense: true),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: TextField(
                      controller: _storeCommission,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(labelText: '佣金比例%', isDense: true),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton.tonal(onPressed: _addStore, child: const Text('添加门店')),
              ),
              for (final store in _stores)
                ListTile(
                  contentPadding: EdgeInsets.zero,
                  leading: const Icon(Icons.store_outlined, color: _seed),
                  title: Text(store['name'].toString()),
                  trailing: Text('${store['commission']}%', style: const TextStyle(color: _muted)),
                ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        Text('活动锁号', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        _card(
          child: Column(
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _eventName,
                      decoration: const InputDecoration(labelText: '活动名称', isDense: true),
                    ),
                  ),
                  const SizedBox(width: 10),
                  FilledButton.tonal(onPressed: _addEvent, child: const Text('添加活动')),
                ],
              ),
              for (final event in _events)
                ListTile(
                  contentPadding: EdgeInsets.zero,
                  leading: const Icon(Icons.event_outlined, color: _seed),
                  title: Text(event['name'].toString()),
                  trailing: TextButton(
                    onPressed: () => _toggleEvent(event['id'] as int, event['status'].toString()),
                    child: Text(
                      event['status'].toString(),
                      style: TextStyle(
                        color: event['status'] == '已锁定' ? const Color(0xFFB3261E) : _seed,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        Text('用户管理', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        _card(
          child: Column(
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _newUsername,
                      decoration: const InputDecoration(labelText: '新账号', isDense: true),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: TextField(
                      controller: _newPassword,
                      obscureText: true,
                      decoration: const InputDecoration(labelText: '密码', isDense: true),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton.tonal(onPressed: _addUser, child: const Text('添加用户')),
              ),
              for (final user in _users)
                ListTile(
                  contentPadding: EdgeInsets.zero,
                  leading: const Icon(Icons.person_outline, color: _seed),
                  title: Text(user['username'].toString()),
                  subtitle: Text(user['role'].toString(), style: const TextStyle(color: _muted, fontSize: 12)),
                ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        Text('价格与限购', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        _card(
          child: Column(
            children: [
              _settingField('2 位数单价', _priceTwo),
              _settingField('4 位数单价', _priceFour),
              _settingField('门店佣金比例%', _commission),
              _settingField('2 位数限购', _twoLimit),
              _settingField('4 位数限购', _fourLimit),
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton(onPressed: _saveSettings, child: const Text('保存设置')),
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),
        _card(
          child: Column(
            children: [
              TextField(
                controller: _oldPassword,
                obscureText: true,
                decoration: const InputDecoration(labelText: '原密码', isDense: true),
              ),
              const SizedBox(height: 10),
              TextField(
                controller: _newPassword2,
                obscureText: true,
                decoration: const InputDecoration(labelText: '新密码', isDense: true),
              ),
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton.tonal(onPressed: _changePassword, child: const Text('修改密码')),
              ),
            ],
          ),
        ),
        const SizedBox(height: 14),
        OutlinedButton.icon(
          onPressed: _logout,
          icon: const Icon(Icons.logout),
          label: const Text('退出登录'),
        ),
      ],
    );
  }

  Widget _settingField(String label, TextEditingController controller) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        children: [
          SizedBox(width: 130, child: Text(label, style: const TextStyle(color: _ink))),
          const SizedBox(width: 10),
          Expanded(
            child: TextField(
              controller: controller,
              keyboardType: TextInputType.number,
              textAlign: TextAlign.right,
              decoration: const InputDecoration(isDense: true),
            ),
          ),
        ],
      ),
    );
  }
}

class AppDatabase {
  AppDatabase._();

  static Database? _db;

  static Future<Database> get instance async {
    if (_db != null) return _db!;
    final databasePath = await getDatabasesPath();
    final file = path.join(databasePath, 'sanbiao_lite.db');
    _db = await openDatabase(file, version: 2, onCreate: _createSchema);
    return _db!;
  }

  static Future<void> _createSchema(Database db, int version) async {
    await db.execute('''
      CREATE TABLE users(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        username TEXT UNIQUE NOT NULL,
        password TEXT NOT NULL,
        role TEXT NOT NULL,
        created_at TEXT NOT NULL
      )
    ''');
    await db.execute('''
      CREATE TABLE orders(
        id TEXT PRIMARY KEY,
        date TEXT NOT NULL,
        two_number TEXT,
        two_quantity INTEGER NOT NULL DEFAULT 0,
        four_number TEXT,
        four_quantity INTEGER NOT NULL DEFAULT 0,
        total REAL NOT NULL,
        redeemed INTEGER NOT NULL DEFAULT 0
      )
    ''');
    await db.execute('''
      CREATE TABLE settings(
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
      )
    ''');
    await db.execute('''
      CREATE TABLE stores(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        commission REAL NOT NULL DEFAULT 0.5
      )
    ''');
    await db.execute('''
      CREATE TABLE events(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        status TEXT NOT NULL
      )
    ''');
    await db.insert('users', {
      'username': 'admin',
      'password': '123456',
      'role': '管理员',
      'created_at': DateTime.now().toString(),
    });
    await db.insert('settings', {'key': 'price_two', 'value': '1'});
    await db.insert('settings', {'key': 'price_four', 'value': '1'});
    await db.insert('settings', {'key': 'commission', 'value': '0.5'});
    await db.insert('settings', {'key': 'limit_two', 'value': '4000'});
    await db.insert('settings', {'key': 'limit_four', 'value': '40'});
    await db.insert('stores', {'name': '默认门店', 'commission': 0.5});
  }

  static Future<bool> userExists(String username) async {
    final db = await AppDatabase.instance;
    final rows = await db.query('users', where: 'username = ?', whereArgs: [username], limit: 1);
    return rows.isNotEmpty;
  }

  static Future<bool> checkUser(String username, String password) async {
    final db = await AppDatabase.instance;
    final rows = await db.query(
      'users',
      where: 'username = ? AND password = ?',
      whereArgs: [username, password],
      limit: 1,
    );
    return rows.isNotEmpty;
  }

  static Future<void> createUser(String username, String password, String role) async {
    final db = await AppDatabase.instance;
    await db.insert('users', {
      'username': username,
      'password': password,
      'role': role,
      'created_at': DateTime.now().toString(),
    });
  }
}
