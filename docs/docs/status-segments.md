---
redirect_from:
  - /status-segments/
---

# Script status segments

`dropterm.status_segment` is retired; its content lives on the [bands page](bands.md): a chip's ctx is [the status mirror a band view receives](bands.md#the-band-views-ctx), its refresh triggers are [when a band view is asked](bands.md#when-a-band-view-is-asked), and its order is registration order (the ordering key is gone). A status chip is now a panel view in the `chips` band ([retired: `dropterm.status_segment`](bands.md#retired-droptermstatus_segment)).
