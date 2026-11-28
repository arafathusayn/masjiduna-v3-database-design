# W3C SCXML 1.0 schema, copied for offline validation

These files are unchanged copies, fetched on 2026-11-28:

- `scxml.xsd`, `scxml-module-core.xsd`, `scxml-module-data.xsd`, `scxml-module-external.xsd`,
  `scxml-attribs.xsd`, `scxml-contentmodels.xsd`, `scxml-datatypes.xsd`, `scxml-copyright.xsd`
  from `https://www.w3.org/2011/04/SCXML/`.
- `xml.xsd` from `https://www.w3.org/2001/xml.xsd`.

`catalog.xml` is this project's file. It maps the address `http://www.w3.org/2001/xml.xsd`,
which `scxml.xsd` imports, to the local copy, so the check runs with `xmllint --nonet`.

The `verify` program runs:

```text
XML_CATALOG_FILES=verification/w3c-scxml/catalog.xml \
  xmllint --nonet --noout --schema verification/w3c-scxml/scxml.xsd statecharts/*.scxml
```

## Licence

The SCXML schema modules carry this notice (from `scxml-copyright.xsd`):

> Copyright ©1998-2007 World Wide Web Consortium (Massachusetts Institute of Technology,
> European Research Consortium for Informatics and Mathematics, Keio University). All Rights
> Reserved. Permission to use, copy, modify and distribute the SCXML Schema modules and their
> accompanying xs:documentation for any purpose and without fee is hereby granted in perpetuity,
> provided that the above copyright notice and this paragraph appear in all copies. The
> copyright holders make no representation about the suitability of these XML Schema modules
> for any purpose. They are provided "as is" without expressed or implied warranty.

`xml.xsd` carries no notice of its own. W3C publishes its documents under the W3C Document
License; that is the licence this copy relies on.
