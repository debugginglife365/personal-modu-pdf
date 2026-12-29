import 'package:material_ui/material_ui.dart';

/// 몇 개의 값을 묻는 창. 글자 칸 또는 고르기.
class Field {
  const Field.text(this.key, this.label, [this.initial = '']) : choices = null;
  const Field.choice(this.key, this.label, this.choices) : initial = '';
  final String key, label, initial;
  final Map<String, Object>? choices;
}

Future<Map<String, Object>?> ask(BuildContext context, String title, List<Field> fields) =>
    showDialog<Map<String, Object>>(context: context, builder: (_) => _Form(title, fields));

class _Form extends StatefulWidget {
  const _Form(this.title, this.fields);
  final String title;
  final List<Field> fields;

  @override
  State<_Form> createState() => _FormState();
}

class _FormState extends State<_Form> {
  late final values = <String, Object>{for (final f in widget.fields) f.key: f.choices?.values.first ?? f.initial};

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(widget.title),
    content: SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final f in widget.fields)
            if (f.choices == null)
              TextFormField(
                initialValue: f.initial,
                decoration: InputDecoration(labelText: f.label),
                onChanged: (v) => values[f.key] = v,
              )
            else ...[
              Padding(padding: const EdgeInsets.only(top: 12, bottom: 4), child: Text(f.label)),
              Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final e in f.choices!.entries)
                    ChoiceChip(
                      label: Text(e.key),
                      showCheckmark: false,
                      selected: values[f.key] == e.value,
                      onSelected: (_) => setState(() => values[f.key] = e.value),
                    ),
                ],
              ),
            ],
        ],
      ),
    ),
    actions: [
      TextButton(onPressed: () => Navigator.pop(context), child: const Text('취소')),
      FilledButton(onPressed: () => Navigator.pop(context, values), child: const Text('확인')),
    ],
  );
}
