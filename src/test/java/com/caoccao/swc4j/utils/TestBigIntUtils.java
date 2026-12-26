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

package com.caoccao.swc4j.utils;

import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Test;

import java.math.BigInteger;
import java.util.List;

public class TestBigIntUtils {
    @Test
    public void testParseSign() {
        for (String raw : List.of("0n", "1n", "1_000n", "0xF_Fn")) {
            Assertions.assertThat(BigIntUtils.parseSign(raw)).as(raw).isEqualTo(Swc4jAstBigIntSign.Plus);
            Assertions.assertThat(BigIntUtils.parseSign("-" + raw)).as(raw).isEqualTo(Swc4jAstBigIntSign.Minus);
        }
        Assertions.assertThat(BigIntUtils.parseSign(null)).isEqualTo(Swc4jAstBigIntSign.NoSign);
    }

    @Test
    public void testParseValue() {
        Assertions.assertThat(BigIntUtils.parseValue(null)).isEqualTo(BigInteger.ZERO);
        Assertions.assertThat(BigIntUtils.parseValue("1_000n")).isEqualTo(BigInteger.valueOf(1000));
        Assertions.assertThat(BigIntUtils.parseValue("0xF_Fn")).isEqualTo(BigInteger.valueOf(255));
        Assertions.assertThat(BigIntUtils.parseValue("0B101n")).isEqualTo(BigInteger.valueOf(5));
        Assertions.assertThat(BigIntUtils.parseValue("0o77n")).isEqualTo(BigInteger.valueOf(63));
        Assertions.assertThat(BigIntUtils.parseValue("0n")).isEqualTo(BigInteger.ZERO);
        // The minus sign of a literal type does not count.
        Assertions.assertThat(BigIntUtils.parseValue("-1n")).isEqualTo(BigInteger.ONE);
        Assertions.assertThat(BigIntUtils.parseValue("-0n")).isEqualTo(BigInteger.ZERO);
        Assertions.assertThat(BigIntUtils.parseValue("-0x1Fn")).isEqualTo(BigInteger.valueOf(31));
        Assertions.assertThat(BigIntUtils.parseValue("-1_0n")).isEqualTo(BigInteger.TEN);
        // Malformed text is an error, not another number.
        for (String raw : List.of("", "123", "123x", "1__2n", "_1n", "1_n", "0x_1n", "0xn", "n", "12a3n", "01n", "0_1n", "0x-1n", "0x+fn", "١n", "0xGn", "0b2n", "-n", "--1n", "- 1n", "+1n", "-01n", "-_1n", "-0xn")) {
            Assertions.assertThatThrownBy(() -> BigIntUtils.parseValue(raw))
                    .as(raw)
                    .isInstanceOf(NumberFormatException.class);
        }
    }
}
