import 'package:material_ui/material_ui.dart';

import '../rust/api/error.dart';
import '../rust/api/app.dart';
import '../rust/api/profile.dart';
import 'form_dialog.dart';
import 'project_forms.dart';

/// How Reports count gross receipts for 44ADA from the year in `basis_from` on:
/// [ProfileInput.cashBasis] is the second
const _bases = ['Accrual (invoiced)', 'Cash (received)'];

/// The business details printed on every invoice, prefilled from what is saved (or the usual
/// SAC code and prefix the first time)
Future<ProfileRow?> profileForm(BuildContext context, CompterApp app) async {
  final input = await app.profileInput();
  if (!context.mounted) return null;
  return FormDialog.show(
    context,
    title: 'Business details',
    fields: [
      FieldSpec(
        InputField.name,
        'Name',
        hint: 'your name or business name',
        initial: input.name,
      ),
      FieldSpec(
        InputField.address,
        'Address',
        hint: 'one line each: street, area, city and PIN',
        initial: input.address.join('\n'),
        multiline: true,
      ),
      FieldSpec(
        InputField.gstin,
        'GSTIN',
        hint: 'blank if not registered: invoices without GST',
        initial: input.gstin,
      ),
      FieldSpec(
        InputField.sacCode,
        'SAC code',
        hint: '998314 IT design & development',
        keyboardType: TextInputType.number,
        initial: input.sacCode,
      ),
      FieldSpec(
        InputField.invoicePrefix,
        'Prefix',
        hint: 'up to 5 letters, e.g. INV',
        initial: input.invoicePrefix,
      ),
      FieldSpec(
        InputField.lutArn,
        'LUT ARN',
        hint: 'needed to invoice clients abroad',
        initial: input.lutArn,
      ),
      FieldSpec(
        InputField.terms,
        'Terms',
        hint: 'one per line, e.g. Bank: HDFC 0001234, IFSC HDFC0000001',
        initial: input.terms.join('\n'),
        multiline: true,
      ),
      FieldSpec(
        InputField.currency,
        'Currency',
        hint: 'what new projects are billed in',
        initial: input.currency,
        options: currencies,
      ),
      FieldSpec(
        InputField.incomeBasis,
        '44ADA basis',
        hint: 'invoices dated in the year, or fees received in it',
        initial: _bases[input.cashBasis ? 1 : 0],
        options: _bases,
      ),
      FieldSpec(
        InputField.basisFrom,
        'From FY',
        hint: 'earlier years keep theirs; switch only with your CA',
        initial: input.basisFrom,
      ),
    ],
    submit: (values) => app.saveProfile(
      input: ProfileInput(
        name: values[InputField.name]!,
        address: values[InputField.address]!.split('\n'),
        gstin: values[InputField.gstin]!,
        sacCode: values[InputField.sacCode]!,
        invoicePrefix: values[InputField.invoicePrefix]!,
        lutArn: values[InputField.lutArn]!,
        terms: values[InputField.terms]!.split('\n'),
        currency: values[InputField.currency]!,
        cashBasis: values[InputField.incomeBasis] == _bases[1],
        basisFrom: values[InputField.basisFrom]!,
      ),
    ),
  );
}
