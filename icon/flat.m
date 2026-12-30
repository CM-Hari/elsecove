// flat <icon.car> <flat.car>: replaces the large ready-made pictures in the first file with the flat ones of the second. Used by make-mac only, never by the app.
#import <Foundation/Foundation.h>
#import <dlfcn.h>
typedef struct { uint16_t what, value; } Token;
typedef struct { uint32_t tag, version, count, order[]; } Format;
@protocol Store
- (id)initWithPath:(NSString *)p; - (id)initWithPath:(NSString *)p forWriting:(BOOL)w; - (const Format *)keyFormat;
- (void)enumerateKeysAndObjectsUsingBlock:(void (^)(const Token *, NSData *, BOOL *))b;
- (void)setAsset:(NSData *)a forKey:(NSData *)k; - (BOOL)writeToDiskAndCompact:(BOOL)c;
@end
static uint32_t at(NSData *d, int i) { uint32_t v; memcpy(&v, (char *)d.bytes + i, 4); return v; }
int main(int n, char **a) { @autoreleasepool {
  dlopen("/System/Library/PrivateFrameworks/CoreUI.framework/CoreUI", RTLD_NOW);
  id<Store> to = [(id<Store>)[NSClassFromString(@"CUIMutableCommonAssetStorage") alloc] initWithPath:@(a[1]) forWriting:YES];
  id<Store> from = [(id<Store>)[NSClassFromString(@"CUICommonAssetStorage") alloc] initWithPath:@(a[2])];
  NSMutableDictionary *flat = [NSMutableDictionary new], *swap = [NSMutableDictionary new];
  // Offsets in a picture's header: 12 width, 16 height, 20 scale x 100, 40 name.
  BOOL (^icon)(NSData *) = ^BOOL(NSData *d) { return d.length > 3000 && at(d, 12) >= 256 && at(d, 12) == at(d, 16); };
  [from enumerateKeysAndObjectsUsingBlock:^(const Token *k, NSData *d, BOOL *stop) { if (icon(d)) flat[@(at(d, 12))] = d; }];
  const Format *f = [to keyFormat];
  [to enumerateKeysAndObjectsUsingBlock:^(const Token *k, NSData *d, BOOL *stop) {
    if (!icon(d) || !strstr((char *)d.bytes + 40, "Elsecove")) return;
    NSMutableData *key = [NSMutableData dataWithLength:f->count * 2]; uint16_t *v = key.mutableBytes;
    for (const Token *t = k; t->what; t++) for (uint32_t i = 0; i < f->count; i++) if (f->order[i] == t->what) v[i] = t->value;
    NSMutableData *new = [flat[@(at(d, 12))] mutableCopy]; uint32_t scale = at(d, 20); memcpy((char *)new.mutableBytes + 20, &scale, 4);
    printf("%u px, scale %u: %lu -> %lu bytes\n", at(d, 12), scale, d.length, new.length); swap[key] = new; }];
  for (NSData *k in swap) [to setAsset:swap[k] forKey:k];
  printf("written: %d\n", [to writeToDiskAndCompact:YES]); return swap.count == 4 ? 0 : 1; } }
