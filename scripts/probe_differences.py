"""Compare ordered probe reports, including rows present on only one side."""
from itertools import zip_longest


def report_differences(baseline, reovim, show):
    missing = object()
    count = 0
    for index, (left, right) in enumerate(zip_longest(baseline, reovim, fillvalue=missing)):
        if left == right:
            continue
        if count < 12:
            for label, row in [('baseline', left), ('reovim', right)]:
                print(index, label + ':', *(['<missing>'] if row is missing else show(row)))
        count += 1
    return count
