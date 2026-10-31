#include <stdio.h>
static int checksum(int x) { return x * 31 + 7; }
static int validate(int x) { return checksum(x) == 100; }
int main(void) { printf("%d\n", validate(3)); return 0; }
