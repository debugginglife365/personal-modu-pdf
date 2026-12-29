import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';

class SearchPick {
  SearchPick(this.page, this.query, [this.hit]);
  final int page;
  final String query;
  final Hit? hit;
}

class SearchScreen extends StatefulWidget {
  const SearchScreen(this.doc, this.initial, {super.key});
  final int doc;
  final String initial;

  @override
  State<SearchScreen> createState() => _SearchScreenState();
}

class _SearchScreenState extends State<SearchScreen> {
  late final input = TextEditingController(text: widget.initial);
  SearchReply? reply;
  List<Outline> items = [];
  bool toc = false, searching = false;
  int asked = 0;

  @override
  void initState() {
    super.initState();
    outline(doc: widget.doc).then((v) {
      if (mounted) setState(() => items = v);
    });
    if (widget.initial.isNotEmpty) search(widget.initial);
  }

  @override
  void dispose() {
    input.dispose();
    super.dispose();
  }

  Future<void> search(String q) async {
    final mine = ++asked;
    if (q.trim().isEmpty) return setState(() => reply = null);
    setState(() {
      searching = true;
      toc = false;
    });
    try {
      final found = await searchPdf(doc: widget.doc, query: q);
      if (mounted && mine == asked) setState(() => reply = found);
    } catch (e) {
      if (mounted && mine == asked) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('찾지 못했습니다. $e')));
    }
    if (mounted && mine == asked) setState(() => searching = false);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    final hits = reply?.hits ?? const <Hit>[];
    Widget note(String text) => Padding(
      padding: const EdgeInsets.all(16),
      child: Text(text, style: TextStyle(color: c.sub)),
    );
    return Scaffold(
      appBar: AppBar(
        title: TextField(
          controller: input,
          autofocus: widget.initial.isEmpty,
          textInputAction: TextInputAction.search,
          decoration: const InputDecoration(hintText: '문서에서 찾기'),
          onSubmitted: search,
        ),
      ),
      body: SafeArea(
        top: false,
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
              child: SizedBox(
                width: double.infinity,
                child: SegmentedButton<bool>(
                  showSelectedIcon: false,
                  segments: [
                    ButtonSegment(value: false, label: Text(reply == null ? '검색' : '검색 ${hits.length}건')),
                    const ButtonSegment(value: true, label: Text('목차')),
                  ],
                  selected: {toc},
                  onSelectionChanged: (v) => setState(() => toc = v.first),
                ),
              ),
            ),
            if (searching) const LinearProgressIndicator(),
            Expanded(
              child: toc
                  ? ListView(
                      children: [
                        if (items.isEmpty) note('이 문서에는 목차가 없습니다.'),
                        for (final t in items)
                          ListTile(
                            contentPadding: EdgeInsets.only(left: 16.0 + t.depth * 16, right: 16),
                            title: Text(t.title),
                            trailing: t.page == null ? null : Text('${t.page! + 1}쪽'),
                            onTap: t.page == null
                                ? null
                                : () => Navigator.pop(context, SearchPick(t.page!, input.text)),
                          ),
                      ],
                    )
                  : ListView.builder(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      itemCount: hits.length + 1,
                      itemBuilder: (context, i) {
                        if (i == hits.length) {
                          final blank = reply?.pagesWithoutText ?? 0;
                          return note(
                            [
                              if (reply != null && hits.isEmpty) '찾는 말이 없습니다.',
                              if (blank > 0) '글자가 없는 $blank쪽(스캔·사진)은 검색되지 않습니다.',
                            ].join('\n'),
                          );
                        }
                        final h = hits[i];
                        return Card(
                          child: ListTile(
                            title: Text.rich(
                              TextSpan(
                                children: [
                                  TextSpan(text: h.before),
                                  TextSpan(
                                    text: h.found,
                                    style: const TextStyle(backgroundColor: Color(0xFFFFE27A), color: Colors.black),
                                  ),
                                  TextSpan(text: h.after),
                                ],
                              ),
                            ),
                            subtitle: Text('${h.page + 1}쪽'),
                            onTap: () => Navigator.pop(context, SearchPick(h.page, input.text, h)),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}
