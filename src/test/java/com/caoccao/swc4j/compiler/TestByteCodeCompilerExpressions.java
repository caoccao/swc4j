/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler;

import com.caoccao.swc4j.exceptions.JsRangeError;
import com.caoccao.swc4j.exceptions.JsTypeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Timeout;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.math.BigInteger;

/**
 * Tests for operators, assignments and conversions in compiled programs.
 */
public class TestByteCodeCompilerExpressions extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAddition(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 1;
                  let b: int = 2;
                  return a+ +b
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return 1.5+"2"
                }""")).isEqualTo("1.52");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return 1+1+1+9+"a"
                }""")).isEqualTo("12a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a"+1+2
                }""")).isEqualTo("a12");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a"+(1+2)
                }""")).isEqualTo("a3");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let b: Boolean = true;
                  return "x"+b
                }""")).isEqualTo("xtrue");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let c: char = "c";
                  return c+"x"
                }""")).isEqualTo("cx");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let c: char = "c";
                  return c+1
                }""")).isEqualTo(100);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let o: Object = "5";
                  return o+1
                }""")).isEqualTo("51");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let o: Object = 5;
                  return o+1
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let o: Object = 5;
                  return o+1
                }""")).isEqualTo("51");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let o: Object = 5;
                  let n: int = o-1;
                  return n
                }""")).isEqualTo(4);
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let s: String = "a";
                  return s*2
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArraysOfReferences(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let a: Integer[] = [5];
                  return a[0]
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a: Object[] = [1];
                  return a[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let a: Integer[] = [null];
                  let b: Integer = 3;
                  a[0] = b;
                  return a[0]
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: Integer[] = [4, 5];
                  return a[0]+a[1]
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a: Integer[] = [null];
                  return a[0]
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[][] = [[1, 2], [3, 4]];
                  return a[1][0]*a[1][1]
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a: String[][] = [["a", "b"]];
                  return a[0][1]
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssertedAssignmentTargets(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const counts: Record<string, number> = { a: 5 };
                  counts["a"]!++;
                  counts.a! += 1;
                  return counts;
                }""")).hasToString("{a=7.0}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = 5;
                  (x as number)++;
                  (x as number) *= 2;
                  return x;
                }""")).isEqualTo(12.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssignmentsAsValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  x += x++ +10;
                  return x
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3];
                  let i: int = 1;
                  return a[i]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3];
                  a[1] = a[2] = 4;
                  return a[1]
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let a: int[] = [1, 2, 3];
                  let l: long = a[1] = 4;
                  return l
                }""")).isEqualTo(4L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [1, 2];
                  let x = a[1] = 4;
                  return x
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 9;
                  {
                    let y: int = x;
                    x = y
                  }
                  return x
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = (1, 2, 10);
                  return x
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  (x) = 3;
                  return x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  (x)++;
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int;
                  let b: int;
                  a = b = 3;
                  return a+b
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  s = 5;
                  return s
                }""")).isEqualTo("5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBigIntegers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): BigInteger {
                  let b: BigInteger = 5n;
                  b += 6;
                  return b
                }""")).isEqualTo(new BigInteger("11"));
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): BigInteger {
                  let b: BigInteger = 5n;
                  b++;
                  return b
                }""")).isEqualTo(new BigInteger("6"));
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return 5n<6n
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBigIntegersWithFractions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return 10n<10.5
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const d: double = 10.5;
                  return 10n >= d
                }""")).isEqualTo(false);
        assertNotCompilable(jdkVersion, """
                export function f(): double {
                  return 10n+1.5
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  const a: bigint = 5n;
                  return a+1.5
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBitOperatorsWithNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const x: number = 4294967301;
                  return x|0
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const x: number = 3000000000;
                  return x>>>0
                }""")).isEqualTo(3.0E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function hash(s: string): number {
                  let h: number = 5381;
                  for (const c of s)h = (h*33)^c.charCodeAt(0);
                  return h>>>0
                }
                export function f(): number {
                  return hash("hello world")
                }""")).isEqualTo(4.173747013E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const x: number = -1;
                  return (x>>>0)/2
                }""")).isEqualTo(2.1474836475E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  let s: number = 42;
                  s = (s*1103515245+12345)&0x7fffffff;
                  return s
                }""")).isEqualTo(1.250496027E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const x: number = 5;
                  return ~x
                }""")).isEqualTo(-6.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const o = {v: 3000000000};
                  o.v |= 0;
                  return o.v
                }""")).isEqualTo(-1.294967296E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const x: any = 4294967301;
                  return x|0
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const h = (s: string): number => {
                    let h = 0;
                    for (let i = 0;i<s.length;i++)h = (h*31+s.charCodeAt(i))|0;
                    return h
                  };
                  return [h("hello world"), h("")]
                }""")).hasToString("[1.794106052E9, 0.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let s: number = 12345;
                  const rnd = (): number => {
                    s ^= s<<13;
                    s ^= s>>>17;
                    s ^= s<<5;
                    return (s>>>0)/4294967296
                  };
                  const r: Array<number> = [];
                  for (let i = 0;i<4;i++)r.push(rnd());
                  return r
                }""")).hasToString("[0.776938705239445, 0.3951726963277906, 0.6557702794671059, 0.455295676831156]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const mul: (a: number, b: number) => number = (a, b) => {
                    const ah = (a>>>16)&0xffff, al = a&0xffff, bh = (b>>>16)&0xffff, bl = b&0xffff;
                    return (al*bl+(((ah*bl+al*bh)<<16)>>>0))|0
                  };
                  return [mul(123456789, 987654321), mul(-5, 7), ~~3.7, ~~-3.7, 3.7|0, -3.7|0]
                }""")).hasToString("[-6.7153019E7, -35.0, 3.0, -3.0, 3.0, -3.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: number = 5;
                  const a: Array<string> = ["p", "q", "r"];
                  const lo: number = 0, hi: number = 2;
                  return [x>>1, (x|0)/2, a[(lo+hi)>>1], x&1, x<<33, (1.9e10|0), x^2.5, -1>>>28]
                }""")).hasToString("[2.0, 2.5, q, 1.0, 10.0, 1.820130816E9, 7.0, 15]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const c: number = 0xff8040;
                  const r = (c>>16)&255, g = (c>>8)&255, b = c&255;
                  return [r, g, b, "#"+((1<<24)+(r<<16)+(g<<8)+b), (r*0.5|0)]
                }""")).hasToString("[255.0, 128.0, 64.0, #33521728, 127.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let c = 0;
                  for (let i = 0;i<9;i++)c = i;
                  const t: Array<number> = [];
                  for (let n = 0;n<256;n++) {
                    let c = n;
                    for (let k = 0;k<8;k++)c = c&1?0xEDB88320^(c>>>1): c>>>1;
                    t.push(c)
                  }
                  const crc = (s: string): number => {
                    let r = -1;
                    for (let i = 0;i<s.length;i++)r = (r>>>8)^t[(r^s.charCodeAt(i))&0xff];
                    return (r^-1)>>>0
                  };
                  return [crc("hello world"), t[1]>>>0, 0xffffffff|0, 0xffffffff>>>0, 0xffffffff&0xf0000000]
                }""")).hasToString("[2.22957957E8, 1.996959894E9, -1.0, 4.294967295E9, -2.68435456E8]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let h = 0x811c9dc5;
                  for (const c of "fnv")h = Math2(h^c.charCodeAt(0));
                  return h>>>0
                }
                function Math2(x: number): number {
                  const lo = (x&0xffff)*16777619;
                  const hi = (((x>>>16)*16777619)&0xffff)*65536;
                  return (lo+hi)|0
                }""")).isEqualTo(3.002452889E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function pop(x: number): number {
                  let c = 0;
                  while (x !== 0) {
                    x &= x-1;
                    c++
                  }
                  return c
                }
                function rev(x: number): number {
                  let r = 0;
                  for (let i = 0;i<32;i++) {
                    r = (r<<1)|(x&1);
                    x >>>= 1
                  }
                  return r>>>0
                }
                export function f(): Object {
                  return [pop(255), pop(-1), rev(1), rev(6)]
                }""")).hasToString("[8.0, 32.0, 2.147483648E9, 1.610612736E9]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const u8 = (x: number) => x&0xff;
                  const i8 = (x: number) => (x<<24)>>24;
                  const h = (x: number) => ((x>>>0)%7);
                  return [u8(-1), i8(200), h(-5), (5.9|0)*2, ((7/2)|0), (-7.5)|0, (2**32+5)|0, (2**53)|0, NaN|0, Infinity>>1]
                }""")).hasToString("[255.0, -56.0, 6.0, 10.0, 3, -7.0, 5.0, 0.0, 0.0, 0.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBoxedIndices(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [7];
                  let x: Integer = 0;
                  return a[x]
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [7];
                  let x: Integer = 0;
                  a[x] = 5;
                  return a[0]
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [7];
                  let x: Integer = 0;
                  a[x]++;
                  return a[0]
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: Integer = 2;
                  let a: int[] = [0, 1, 2];
                  return a[i]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: long = 1;
                  let a: int[] = [4, 5];
                  return a[i]
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComparisonsOfBoxedValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a: Integer = 1000;
                  let b: Integer = 1000;
                  return a == b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a: Integer = 5;
                  let b: long = 5;
                  return a == b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a: Integer = null;
                  return a == 3
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a: Integer = 4;
                  return a>3
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a = [4];
                  return a[0]>3
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComparisonsOfCharacters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const c: char = 'b';
                  return c >= 'a' && c <= 'z'
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComparisonsWithNaN(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: double = 0.0;
                  return (x/x)<1
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: float = 0;
                  let v: float = x/x;
                  return v <= x
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: double = 0;
                  return x< x/x
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: double = 0;
                  return x <= x/x
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: double = 0;
                  let n: double = x/x;
                  return n == n
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: double = 0;
                  let n: double = x/x;
                  return n != n
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: float = 0;
                  let n: float = x/x;
                  return n >= n
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: double = 0;
                  let n: double = x/x;
                  if (n<1 || n >= 1)return 1;
                  return 2
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompoundAssignmentsOfMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  x: int = 5;
                  f(): int {
                    this.x += 2;
                    return this.x;
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  static x: int = 5;
                  static f(): int {
                    A.x *= 2;
                    return A.x;
                  }
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [5];
                  a[0] += 2;
                  return a[0]
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [5];
                  a[0] += 2;
                  return a[0]
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = {x: 5};
                  a.x += 2;
                  return a.x
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Parent {
                    x: int = 2;
                  }
                  export class Test extends Parent {
                    f(): int {
                      super.x += 4;
                      return super.x;
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3];
                  let i: int = 0;
                  a[i++] += 6;
                  return a[0]*i
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3];
                  let i: int = 0;
                  a[i++] = a[i++]+a[i++]+8;
                  return a[0]
                }""")).isEqualTo(13);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let a: long[] = [1, 2];
                  a[0] += 6;
                  return a[0]
                }""")).isEqualTo(7L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let a: double[] = [5];
                  a[0] /= 2;
                  return a[0]
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: short[] = [1, 2];
                  a[1]++;
                  return a[1]
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: byte[] = [127];
                  a[0]++;
                  return a[0]
                }""")).isEqualTo(-128);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [1, 2];
                  a[1] *= 4;
                  return a[1]
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [5];
                  a[0] *= 0.5;
                  return a[0]
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = ["a"];
                  a[0] += 1;
                  return a[0]
                }""")).isEqualTo("a1");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {x: 1};
                  m["x"] += 2;
                  return m.x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {x: 1};
                  m.x++;
                  return m.x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {x: 1};
                  return m.x++
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {x: 1};
                  return ++m.x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let m = {a: {b: 4}};
                  m.a.b += 6;
                  return m.a.b
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [[1, 5]];
                  return a[0][1]
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [[1, 5]];
                  a[0][1] = 9;
                  return a[0][1]
                }""")).isEqualTo(9);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompoundAssignmentsOfMixedTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 5;
                  a *= 2.5;
                  return a
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 5;
                  a /= 1.5;
                  return a
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompoundAssignmentsOfNarrowAndBoxedVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): byte {
                  let a: byte = 3;
                  a += 2;
                  return a
                }""")).isEqualTo((byte) 5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): short {
                  let a: short = 3;
                  a *= 2;
                  return a
                }""")).isEqualTo((short) 6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let x: Integer = 3;
                  x += 2;
                  return x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    let a: Integer = 3;
                    a += 4;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let i: Integer = null;
                  return "x"+i
                }""")).isEqualTo("xnull");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: Integer = 1;
                  i += 2;
                  return i
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let i: Integer = 1;
                  return ++i
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let i: Integer = 1;
                  return i++
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let l: Long = 1;
                  l += 2;
                  return l
                }""")).isEqualTo(3L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): char {
                  let c: char = "a";
                  c += 1;
                  return c
                }""")).isEqualTo('b');
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let b: boolean = true;
                  b &= false;
                  return b
                }""")).isEqualTo(false);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompoundShifts(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let a: long = 3;
                  a <<= 2;
                  return a
                }""")).isEqualTo(12L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: long = 16;
                  x >>= 2;
                  return x
                }""")).isEqualTo(4L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: long = 16;
                  x >>>= 2;
                  return x
                }""")).isEqualTo(4L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return -1>>5
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return -1>>>1
                }""")).isEqualTo(2147483647);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: long = 1;
                  return x<<3
                }""")).isEqualTo(8L);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConditionalExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return true?1: 2
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let c: boolean = false;
                  return c?1.5: 2
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let c: boolean = false;
                  return c?1: 2.5
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let c: boolean = false;
                  return c?1: null
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let c: boolean = true;
                  let i: Integer = 4;
                  return c?i: null
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConditionalsWithTargetType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const c = true;
                  const l: Array<P> = c?[{x: 1}]: [];
                  return l[0].x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const c = true;
                  const l: Array<(x: int) => int> = c?[x => x+1]: [];
                  return l[0](1)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const c = true;
                  const m: Record<string, P> = c?{a: {x: 1}}: {};
                  return m.a.x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const b = true;
                  const a: Array<number> = b?[1, 2]: [];
                  return a
                }""")).hasToString("[1.0, 2.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const b = true;
                  const a: Record<string, number> = b?{a: 1}: {};
                  return a
                }""")).hasToString("{a=1.0}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int[]): int {
                  return a.length
                }
                export function f(): int {
                  const b = true;
                  return g(b?[1, 2]: [3])
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConditions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: Boolean = false;
                  if (x)return 1;
                  return 0
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: Boolean = false;
                  return x?1: 0
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: long = 0;
                  return x?1: 0
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: String = null;
                  if (x)return 1;
                  return 0
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: double = 0;
                  let v: double = x/x;
                  if (v)return 1;
                  return 0
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let s: String = "a";
                  return !!s
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return !0
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConversions(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let s: String = "a";
                  return s
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): boolean {
                  let s: int = 1;
                  return s
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let s: Object[] = [1];
                  return s
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  return 1
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): float {
                  return 0.1
                }""")).isEqualTo(0.1F);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): float {
                  let f: float = 0.1;
                  return f
                }""")).isEqualTo(0.1F);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Long {
                  return 5
                }""")).isEqualTo(5L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Double {
                  return 5
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return 5
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Byte {
                  return 5
                }""")).isEqualTo((byte) 5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): short {
                  return -7
                }""")).isEqualTo((short) -7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  return null
                }""")).isNull();
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  return null
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const x: long = 7;
                  return x as int
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  const x: int = 7;
                  return x as double
                }""")).isEqualTo(7.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const x: Object = "s";
                  return x as String
                }""")).isEqualTo("s");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const x: Object = 8;
                  return x as int
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const x: Object = 8.9;
                  return x as int
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const x = [1, 2, 3];
                  let t: int = 0;
                  for (const y of x)t += y;
                  return t
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "n";
                  return s!
                }""")).isEqualTo("n");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConvertedReturnValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: int = 2;
                  return x
                }""")).isEqualTo(2L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: Integer = 2;
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(): int {
                      return 2;
                    }
                    f(): long {
                      return this.g();
                    }
                  }
                }""")).isEqualTo(2L);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    x: int = 5;
                    f(): long {
                      return this.x;
                    }
                  }
                }""")).isEqualTo(5L);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    x: int = 3;
                    f(): Integer {
                      return this.x;
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: Integer = null;
                  return x ?? 3
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDecimalLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return 5.0 / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = 5.0;
                  return x + 2147483647;
                }""")).isEqualTo(2.147483652E9D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: number = 1;
                  return a / -0.0;
                }""")).isEqualTo(Double.NEGATIVE_INFINITY);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return [
                    5.0 / 2,
                    1e3 / 3,
                    7.0,
                    3.0 + 4,
                    -0.0 === 0,
                    1 / -0.0,
                    2.50,
                    0x10 / 3 | 0,
                    .5 + 1.,
                    1_000.0 / 3,
                  ].join();
                }""")).isEqualTo("2.5,333.3333333333333,7,7,true,-Infinity,2.5,5,1.5,333.3333333333333");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDiscardedValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    x+1;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    x>0?x++: x--;
                  }
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    x && x++;
                  }
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    let a: int[] = [1];
                    a?.length;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    let a = [1];
                    a[0] = 4;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    let a = {x: 1};
                    a.x = 4;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (x>0) {
                    let a: long[] = [1];
                    a[0] = 3;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let v: long = 7;
                  let a: int[] = [1, 2];
                  a[0] = v;
                  return a[0]
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    x: long = 2;
                    f(): int {
                      this.x = 3;
                      return 4;
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3];
                  let k: int = 0;
                  a[k++];
                  return k+a.length-1
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = (null, 3);
                  return x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  let y: int = (null, x++, [1], x+3);
                  return y
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  if ((null, true))x = 1;
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 5;
                  (x, null, "a");
                  return x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  null;
                  "a";
                  1.5;
                  5n;
                  [x];
                  ({a: x++});
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  for (;i<1;null, i++) {}
                  return i
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return (1, true)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a: int[] = [1, 2];
                  return (a[0] = 3, a[0]+4)
                }""")).isEqualTo(7);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEqualityOfObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { x: 1 };
                  let b: any = { x: 1 };
                  return a === b;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1];
                  let b = [1];
                  return a === b;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1];
                  let b = [1];
                  return [a].indexOf(b);
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = {};
                  a.a = a;
                  let b: any = {};
                  b.a = b;
                  return a === b;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = 1n;
                  return x === 1;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1n];
                  return a.includes(1);
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { x: 1, y: 2 };
                  let l = [a, { x: 1, y: 2 }];
                  return [
                    l.indexOf(a),
                    l.indexOf({ x: 1, y: 2 } as any),
                    l.includes(a),
                    a === l[0],
                    [1] === ([1] as any),
                    [[1]].includes([1]),
                    a == l[1],
                  ].join();
                }""")).isEqualTo("0,-1,true,true,false,false,false");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  x = 1;
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  let q: P = c;
                  let l: P[] = [p];
                  let m = [c];
                  return [p === q, (p as any) === c, l.indexOf(q), m.includes(p as any), l.includes({ x: 1 })]
                    .join();
                }""")).isEqualTo("true,true,0,true,false");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testErasedElements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [5];
                  return a[0]
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = {x: 5};
                  return a.x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a = ["hey"];
                  return a[0]
                }""")).isEqualTo("hey");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a = {x: "hey"};
                  return a.x
                }""")).isEqualTo("hey");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2];
                  let x: int = a[0];
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2];
                  return a.pop()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let o: Object = [1, 2];
                  return o.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let o: Object = {k: 5};
                  return o["k"]
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testExponentiation(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return 2**5
                }""")).isEqualTo(32);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLargeBigIntegers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: bigint = 123456789012345678901234567890n;
                  return ""+x
                }""")).isEqualTo("123456789012345678901234567890");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: bigint = 5n;
                  return a+1n
                }""")).hasToString("6");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralsOutOfRange(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let x: int = 3000000000;
                  return x
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): byte {
                  let x: byte = 300;
                  return x
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): char {
                  const c: char = "abc";
                  return c
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): char {
                  const c: char = "";
                  return c
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return 300 as byte
                }""")).isEqualTo(44);
        assertNotCompilable(jdkVersion, """
                export function f(): byte {
                  return 300
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): byte {
                  return (true?300: 1) as byte
                }""")).isEqualTo((byte) 44);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return (false?1: 2.5) as int
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLogicalAssignments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  let y: int = 2;
                  x ||= y++;
                  return 10*x+y
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  let y: int = 1;
                  x &&= y++;
                  return x*10+y
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "a";
                  let t: String = "b";
                  s ??= t;
                  return s
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 2;
                  x **= 4;
                  return x
                }""")).isEqualTo(16);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let b: boolean = false;
                  b ||= true;
                  return b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [0];
                  a[0] ||= 3;
                  return a[0]
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {};
                  m.x ??= 4;
                  return m.x
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = {x: 4};
                  m.x ??= 5;
                  return m.x
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 8;
                  x ??= 4;
                  return x
                }""")).isEqualTo(8);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLogicalOperandsWithOtherTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let d: double = 0.5;
                  return d || 7
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let d: double = 0.5;
                  let x: int = d && 7;
                  return x
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let d: long = 4294967296;
                  return d || 7
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): byte {
                  let i: int = 256;
                  let b: byte = i || 5;
                  return b
                }""")).isEqualTo((byte) 0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let n: int = 0;
                  let s: String = n || "a";
                  return s
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLogicalOperators(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  return x || 5
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  return x && 5
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  return s || "d"
                }""")).isEqualTo("d");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = null;
                  return s ?? "d"
                }""")).isEqualTo("d");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let s: Object = null;
                  return s ?? 3
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 3;
                  const y: int = x>2?x: 0;
                  return y
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: Integer = null;
                  return (x == null)?2: x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 5;
                  return x>3 && x<10?1: 0
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let x: int = 5;
                  const b: boolean = x>3 && x<10;
                  return b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let s: String = "a";
                  const b: boolean = s && s.length>0;
                  return b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let s: String = "a";
                  return !(s && s.length>0)
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let s: String = "a";
                  return s && s
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    @Timeout(10)
    public void testLongChains(JdkVersion jdkVersion) throws Exception {
        // The type of each member needs the type of the previous one, which must not be inferred repeatedly
        String members = """
                class A {
                  a: Array<A> = [];
                  v: int = 1;
                  g: () => A = () => this;
                }
                export function f(): int {
                  const a = new A();
                  a.a.push(a);
                  return %s.v
                }""";
        Assertions.assertThat(run(jdkVersion, "$", members.formatted("a" + ".a[0]".repeat(40)))).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", members.formatted("a" + ".a.slice(0)[0]".repeat(40)))).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", members.formatted("a" + ".g()".repeat(40)))).isEqualTo(1);
        compile(jdkVersion, "export function f(o: Object): Object { return o" + ".a".repeat(80) + " }", false);
        compile(jdkVersion, "export function f(o: Object): Object { return o" + "?.a".repeat(80) + " }", false);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMembersOfErasedObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {a: {b: "b"}};
                  return m.a["b"]
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {a: [1, 2, 3]};
                  return m.a[2]
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const m = {a: [1, 2, 3]};
                  return m.a.length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {a: 1};
                  return m.b
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const m = {"1": 2};
                  return m["1"]
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMixedBigIntOperands(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 1.5;
                  return x + y;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 0.5;
                  return x / y;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = NaN;
                  return x + y;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 1.5;
                  try {
                    x += y;
                    return x;
                  } catch (e) {
                    return e.name;
                  }
                }""")).isEqualTo("TypeError");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 1.5;
                  return x ** y;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x = 5n;
                  let y: any = 1.5;
                  return x << y;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 1.5;
                  return y ** x;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: any = 5n;
                  let y: any = 1.5;
                  return y << x;
                }""")).isInstanceOf(JsTypeError.class);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNarrowIncrements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: byte = 127;
                  a++;
                  return a
                }""")).isEqualTo(-128);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: short = 32767;
                  a++;
                  return a
                }""")).isEqualTo(-32768);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: byte = 127;
                  let b: int = ++a;
                  return b
                }""")).isEqualTo(-128);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNegativeLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  return -2
                }""")).isEqualTo(-2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): float {
                  return -2
                }""")).isEqualTo(-2.0F);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let d: double = -2;
                  return d
                }""")).isEqualTo(-2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  return -0.0
                }""")).isEqualTo(-0.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 5;
                  return -x
                }""")).isEqualTo(-5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: int = 5;
                  return -x
                }""")).isEqualTo(-5L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: short = 5;
                  return ~x
                }""")).isEqualTo(-6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): float {
                  return -1.5
                }""")).isEqualTo(-1.5F);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  return -9223372036854775808
                }""")).isEqualTo(Long.MIN_VALUE);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  return 9007199254740993
                }""")).isEqualTo(9007199254740993L);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNonNullAssertionsInOptionalChains(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  b: A = null;
                  c: int = 1
                }
                export function f(): Object {
                  const a: A = null;
                  return a?.b!.c
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<A >= [];
                  v: int = 1;
                  b: A = null
                }
                export function f(): Object {
                  const a = new A();
                  a.l.push(new A());
                  a.b = a;
                  return a?.b!.l[0]?.v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<int >= [1, 2]
                }
                export function f(): Object {
                  let a: A = new A();
                  return a?.l?.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<int >= [1, 2]
                }
                export function f(): Object {
                  let a: A = null;
                  return a?.l?.length
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<int >= null
                }
                export function f(): Object {
                  let a: A = new A();
                  return a.l?.map(x => x+1)?.length
                }""")).isNull();
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullInTemplates(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return `${null}`
                }""")).isEqualTo("null");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return `${true?null:null}`
                }""")).isEqualTo("null");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullishCoalescingWithTargetType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function k(h?: (x: int) => int): int {
                  const g: (x: int) => int = h ?? (x => x+1);
                  return g(1)
                }
                export function f(): int {
                  return k()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  cb: (x: int) => int;
                  constructor(cb?: (x: int) => int) {
                    this.cb = cb ?? (x => x+1)
                  }
                }
                export function f(): int {
                  return new A().cb(1)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function k(h?: (x: int) => int): int {
                  const g = h ?? (x => x+1);
                  return g(1)
                }
                export function f(): int {
                  return k()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  let q: P = null;
                  const p: P = q ?? {x: 1};
                  return p.x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = null;
                  a = a ?? [1, 2];
                  return a.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let q: Array<number> = null;
                  const a: Array<number> = q ?? [1, 2];
                  return a
                }""")).hasToString("[1.0, 2.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalCallsOfRequiredReceivers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                class A {
                  m(): string {
                    return "ok";
                  }
                }
                function f() {
                  let a: A | null = null;
                  return a.m?.() ?? "no";
                }"""))
                .isInstanceOf(NullPointerException.class);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m() {
                    return "ok";
                  }
                  f: (() => string) | null = null;
                }
                function f() {
                  let a = new A();
                  let b: A | null = null;
                  let r = "";
                  try {
                    r = (b as any as A).m?.();
                  } catch (e) {
                    r = "npe";
                  }
                  return [r, b?.m?.() ?? "u", a.m?.(), a.f?.() ?? "nf", a?.f?.() ?? "nf2"].join();
                }""")).isEqualTo("npe,u,ok,nf,nf2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalChains(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let a: int[] = [2];
                  return a?.[0]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a: String[] = ["ab"];
                  return a?.[0]
                }""")).isEqualTo("ab");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Integer {
                  let x: String = "abc";
                  return x?.length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Tgt {
                    g(): String {
                      return "ok"
                    }
                  }
                  export class Test {
                    f(): String {
                      let a: Tgt = new Tgt();
                      return a?.g()
                    }
                  }
                }""")).isEqualTo("ok");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Acc {
                    g(): void {}
                  }
                  export class Test {
                    f(): int {
                      let a: Acc = null;
                      a?.g();
                      return 1
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Acc {
                    g(): void {}
                  }
                  export class Test {
                    f(): int {
                      let a: Acc = new Acc();
                      a?.g();
                      return 1
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: String = "a";
                  return x?.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: String = null;
                  return x?.trim()
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a: int[] = null;
                  return a?.[0]
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a: int[] = [3];
                  return a?.[0]
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let s: String = "ab";
                  return s?.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = null;
                  return `${s?.trim()}`
                }""")).isEqualTo("null");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class L {
                    next: L = null;
                    v: int = 1
                  }
                  export class Test {
                    f(): Object {
                      return new L().next?.next?.v
                    }
                  }
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, 2];
                  return a?.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a?.push(3)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Object[] = null;
                  return a?.indexOf(1)
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const s: String = "ab";
                  return s?.charAt(1)?.toString()
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  const s: String = null;
                  s?.charAt(i++);
                  return i+1
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPrivateNamesWithIn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  #x: int = 1;
                  static is(o: Object): boolean {
                    return #x in o
                  }
                }
                export function f(): boolean {
                  return A.is(new A())
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPropertiesOfErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error("x")
                  } catch (e) {
                    return e.message
                  }
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const e = new Error("x");
                  return e.message
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const e = new Error("x");
                  return e.name
                }""")).isEqualTo("Error");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error("m")
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("Error");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRoundedNumberLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x = 9223372036854775808;
                  return x
                }""")).isEqualTo(9.223372036854776E18D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const a: float = 1.00000017881393432617187499;
                  const b: float = 1.0000001;
                  return a == b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const x: float = 1.00000017881393432617187499;
                  switch (x) {
                    case 1.00000017881393432617187499: return 1
                  }
                  return 0
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfies(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): Object {
                  const p = {x: 1} satisfies P;
                  return p.x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x = 5 satisfies number;
                  return x
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testShiftsByLargeNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: number = 1;
                  let y: any = 1e20;
                  return x << y;
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: number = 1;
                  let y: any = Infinity;
                  return x << y;
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = 1n;
                  return a >> 4294967296n;
                }""")).hasToString("0");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = 1n;
                  return a >> 4294967296n;
                }""")).hasToString("0");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = 2n;
                  return a ** 4294967296n;
                }"""))
                .isInstanceOf(JsRangeError.class).hasMessage("Maximum BigInt size exceeded");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = 5n;
                  let b: any = 7n;
                  return [
                    typeof a,
                    typeof b,
                    a === 5n,
                    (a as any) === 5,
                    (a as any) == 5,
                    a < b,
                    a < 6,
                    b > 6.5,
                    [a].includes(5n),
                    [a as any].includes(5),
                    a << 2n,
                    a >> 100n,
                    -a >> 100n,
                    a ** 2n,
                    (0n) ** 99999999999n,
                    (-1n) ** 3n,
                    (1n) ** 99999999999999999999n,
                  ].join();
                }""")).isEqualTo("bigint,bigint,true,false,true,true,true,true,true,false,20,0,-1,25,0,-1,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: string[] = ["", "", ""];
                  try {
                    (2n) ** (-1n);
                  } catch (e) {
                    r[0] = (e as Error).name;
                  }
                  try {
                    (1n) << 99999999999n;
                  } catch (e) {
                    r[1] = (e as Error).name;
                  }
                  let a: any = 3n;
                  try {
                    a ** 9999999999n;
                  } catch (e) {
                    r[2] = (e as Error).name;
                  }
                  return r.join();
                }""")).isEqualTo("RangeError,RangeError,RangeError");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: number = 1;
                  let y: any = 4294967297;
                  let z: any = -1;
                  let q: any = 2.9;
                  let i: int = 8;
                  return [x << y, x >> z, x >>> z, i >> q, i << y, 1 << q, x & y, i | q].join();
                }""")).isEqualTo("2,0,0,2,16,4,1,10");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTaggedTemplates(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    t(s: String[], v: int): String {
                      return s[0]+v+s[1]
                    }
                    f(): String {
                      return this.t`x${1}y`
                    }
                  }
                }""")).isEqualTo("x1y");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static t(s: String[], v: int): String {
                      return s[0]+v+s[1]
                    }
                    static r: String = Test.t`x${1}y`;
                    f(): String {
                      return Test.r
                    }
                  }
                }""")).isEqualTo("x1y");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function t(s: String[], v: int): String {
                  return s[0]+v+s[1]
                }
                export function f(): String {
                  return t`x${1}y`
                }""")).isEqualTo("x1y");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function t(s: String[], v: int): String {
                  return s[0]+v+s[1]
                }
                export function f(): String {
                  const g = (): String => t`x${1}y`;
                  return g()
                }""")).isEqualTo("x1y");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTemplateStringsArray(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function t(s: TemplateStringsArray, ...v: Object[]): string {
                  return s[0]+"/"+v[0]+"/"+s[1]
                }
                export function f(): string {
                  return t`a${1}b`
                }""")).isEqualTo("a/1/b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeOfAndVoid(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a = [1];
                  return typeof a[0]
                }""")).isEqualTo("number");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return typeof null
                }""")).isEqualTo("object");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return void 0
                }""")).isNull();
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeofBigIntegers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = 1n;
                  return typeof a;
                }""")).isEqualTo("bigint");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = 1n;
                  return typeof a;
                }""")).isEqualTo("bigint");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number | bigint) {
                  return typeof x === "bigint" ? x * 2n : x / 2;
                }
                function f() {
                  return [g(5), g(5n)].join();
                }""")).isEqualTo("2.5,10");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeofFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const g: Object = (x: int) => x;
                  return typeof g
                }""")).isEqualTo("function");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(cb?: (x: number) => number, o?: {a: number}): Object {
                  return [typeof cb === "function"?cb(1): "nocb", typeof cb !== "undefined", typeof o === "undefined"]
                }
                export function f(): Object {
                  return [g(), g(x => x+1, {a: 1})]
                }""")).hasToString("[[nocb, false, true], [2.0, true, false]]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeofNull(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|null): boolean {
                  return typeof x === "string"
                }
                export function f(): Object {
                  return [g(null), g("a")]
                }""")).hasToString("[false, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|null): string {
                  return typeof x
                }
                export function f(): Object {
                  return [g(null), g("a")]
                }""")).hasToString("[object, string]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number|null): string {
                  return typeof x
                }
                export function f(): Object {
                  return [g(null), g(1)]
                }""")).hasToString("[object, number]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x?: string): boolean {
                  return typeof x !== "undefined"
                }
                export function f(): Object {
                  return [g(), g("a")]
                }""")).hasToString("[false, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Array<int>|null): string {
                  return typeof x
                }
                export function f(): Object {
                  return [g(null), g([1])]
                }""")).hasToString("[object, object]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: {a?: string} = {};
                  return [typeof o.a, typeof o.a === "undefined", typeof o.a === "string"]
                }""")).hasToString("[object, true, false]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (): void => {};
                  const n = 5;
                  return [typeof n === "undefined", typeof undefined, typeof null, "undefined" !== typeof n, (typeof "a") == "undefined"]
                }""")).hasToString("[false, undefined, object, true, false]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<any> = [1, "a", null, true, [1], {}];
                  return a.map(x => typeof x)
                }""")).hasToString("[number, string, object, boolean, object, object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnaryPlus(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [5];
                  return +a[0]
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnaryPlusOnBigInt(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return +(5n);
                }""")).isEqualTo(BigInteger.valueOf(5));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return +(-5n);
                }""")).isEqualTo(BigInteger.valueOf(-5));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const x: bigint = 5n;
                  return +x;
                }""")).isEqualTo(BigInteger.valueOf(5));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = 5n;
                  return +(x as bigint);
                }""")).isEqualTo(BigInteger.valueOf(5));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidCallsAsOperands(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  const g = (): void => {
                    x = 1
                  };
                  x == 0 && g();
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  const g = (): void => {
                    x = 1
                  };
                  x == 0 || g();
                  return x
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  const g = (): void => {
                    x = 1
                  };
                  const h = (): int => {
                    x = 2;
                    return 3
                  };
                  x == 0?g(): h();
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1];
                  const g = (): void => {};
                  a.length>0?a.push(1): g();
                  return a.length-1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  let o: Object = null;
                  const g = (): void => {
                    x = 1
                  };
                  o ?? g();
                  return x
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidCallsInStrings(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                export function f(): String {
                  const g = (): void => {};
                  return `a${g()}`
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): String {
                  const g = (): void => {};
                  return "a"+g()
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  log(): void {}
                }
                export function f(): String {
                  return "a"+new A().log()
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): String {
                  const g = (): void => {};
                  let s: String = "a";
                  s += g();
                  return s
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  const g = (): void => {};
                  return JSON.stringify(g())
                }""");
    }
}
