/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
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

package com.caoccao.swc4j.ast.expr.lit;

import com.caoccao.swc4j.ast.Swc4jAst;
import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import com.caoccao.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.visitors.ISwc4jAstVisitor;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.swc4j.constants.ISwc4jConstants;
import com.caoccao.swc4j.jni2rust.*;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.AssertionUtils;
import com.caoccao.swc4j.utils.StringUtils;

import java.math.BigInteger;
import java.util.List;
import java.util.Optional;

/**
 * The type swc4j ast big int.
 */
@Jni2RustClass(filePath = Jni2RustFilePath.AstUtils, customFromJava = true, customToJava = true)
public class Swc4jAstBigInt
        extends Swc4jAst
        implements ISwc4jAstLit, ISwc4jAstPropName, ISwc4jAstTsLit, ISwc4jAstCoercionPrimitive {
    /**
     * The Raw.
     */
    @Jni2RustField(atom = true)
    protected Optional<String> raw;
    /**
     * The Sign.
     */
    @Jni2RustField(ignore = true)
    protected Swc4jAstBigIntSign sign;
    /**
     * The Value.
     */
    @Jni2RustField(box = true)
    protected BigInteger value;

    /**
     * Instantiates a new swc4j ast big int.
     *
     * @param sign the sign
     * @param raw  the raw
     * @param span the span
     */
    @Jni2RustMethod
    public Swc4jAstBigInt(
            Swc4jAstBigIntSign sign,
            @Jni2RustParam(optional = true) String raw,
            Swc4jSpan span) {
        super(span);
        setRaw(raw);
        setSign(sign);
    }

    /**
     * Create swc4j ast big int.
     *
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create() {
        return create(Swc4jAstBigIntSign.NoSign, null);
    }

    /**
     * Create swc4j ast big int.
     *
     * @param raw the raw
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create(String raw) {
        return create(Swc4jAstBigIntSign.Plus, raw);
    }

    /**
     * Create swc4j ast big int.
     *
     * @param sign the sign
     * @param raw  the raw
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create(Swc4jAstBigIntSign sign, String raw) {
        return new Swc4jAstBigInt(sign, raw, Swc4jSpan.DUMMY);
    }

    /**
     * Parse the raw text of a BigInt literal, such as {@code 1_000n} or {@code 0xFFn}, into its value.
     *
     * @param raw the raw text with the {@code n} suffix, which may have numeric separators between digits and a
     *            binary, octal or hexadecimal prefix
     * @return the value, or zero if the raw text is empty
     * @throws NumberFormatException if the raw text is not empty and is not a BigInt literal, e.g. {@code 123},
     *                               {@code 123x} or {@code 1__2n}
     * @since 3.0.0
     */
    public static BigInteger parseRaw(String raw) {
        if (StringUtils.isEmpty(raw)) {
            return BigInteger.ZERO;
        }
        if (!raw.endsWith(ISwc4jConstants.N)) {
            throw new NumberFormatException("BigInt " + raw + " does not end with " + ISwc4jConstants.N);
        }
        String digits = raw.substring(0, raw.length() - ISwc4jConstants.N.length());
        int radix = 10;
        if (digits.length() > 2 && digits.charAt(0) == '0') {
            radix = switch (Character.toLowerCase(digits.charAt(1))) {
                case 'x' -> 16;
                case 'o' -> 8;
                case 'b' -> 2;
                default -> 10;
            };
            if (radix != 10) {
                digits = digits.substring(2);
            }
        }
        if (digits.isEmpty() || (radix == 10 && digits.length() > 1 && digits.startsWith("0"))) {
            throw new NumberFormatException("Invalid BigInt " + raw);
        }
        boolean afterDigit = false;
        for (int i = 0; i < digits.length(); ++i) {
            char c = digits.charAt(i);
            if (c == '_' && afterDigit && i + 1 < digits.length()) {
                afterDigit = false;
            } else if (c <= 127 && Character.digit(c, radix) >= 0) {
                afterDigit = true;
            } else {
                throw new NumberFormatException("Invalid BigInt " + raw);
            }
        }
        return new BigInteger(digits.replace("_", ""), radix);
    }

    @Override
    public boolean asBoolean() {
        return !BigInteger.ZERO.equals(value);
    }

    @Override
    public byte asByte() {
        return value.byteValue();
    }

    @Override
    public double asDouble() {
        return value.doubleValue();
    }

    @Override
    public float asFloat() {
        return value.floatValue();
    }

    @Override
    public int asInt() {
        return value.intValue();
    }

    @Override
    public long asLong() {
        return value.longValue();
    }

    @Override
    public short asShort() {
        return value.shortValue();
    }

    @Override
    public String asString() {
        return toString();
    }

    @Override
    public List<ISwc4jAst> getChildNodes() {
        return EMPTY_CHILD_NODES;
    }

    /**
     * Gets raw.
     *
     * @return the raw
     */
    @Jni2RustMethod
    public Optional<String> getRaw() {
        return raw;
    }

    /**
     * Gets sign.
     *
     * @return the sign
     */
    @Jni2RustMethod
    public Swc4jAstBigIntSign getSign() {
        return sign;
    }

    @Override
    public Swc4jAstType getType() {
        return Swc4jAstType.BigInt;
    }

    /**
     * Gets value.
     *
     * @return the value
     */
    @Jni2RustMethod
    public BigInteger getValue() {
        return value;
    }

    @Override
    public boolean replaceNode(ISwc4jAst oldNode, ISwc4jAst newNode) {
        return false;
    }

    /**
     * Sets raw.
     *
     * @param raw the raw
     * @return the raw
     */
    public Swc4jAstBigInt setRaw(String raw) {
        BigInteger parsed = parseRaw(raw);
        this.raw = Optional.ofNullable(raw);
        value = parsed;
        sign = parsed.signum() == 0 ? Swc4jAstBigIntSign.NoSign : Swc4jAstBigIntSign.Plus;
        return this;
    }

    /**
     * Sets sign.
     *
     * @param sign the sign
     * @return the sign
     */
    public Swc4jAstBigInt setSign(Swc4jAstBigIntSign sign) {
        AssertionUtils.notNull(sign, "Sign");
        this.sign = value.signum() == 0 ? Swc4jAstBigIntSign.NoSign
                : sign == Swc4jAstBigIntSign.Minus ? sign : Swc4jAstBigIntSign.Plus;
        return this;
    }

    /**
     * Sets value.
     *
     * @param value the value
     * @return this literal
     * @throws IllegalArgumentException if the value is negative. Use a unary minus expression around a positive literal.
     */
    public Swc4jAstBigInt setValue(BigInteger value) {
        if (AssertionUtils.notNull(value, "Value").signum() < 0) {
            throw new IllegalArgumentException("Use a unary minus expression for a negative BigInt");
        }
        this.value = value;
        sign = value.signum() == 0 ? Swc4jAstBigIntSign.NoSign : Swc4jAstBigIntSign.Plus;
        raw = Optional.of(value.toString() + ISwc4jConstants.N);
        return this;
    }

    @Override
    public String toString() {
        return raw.orElseGet(() -> {
            String signString = sign == Swc4jAstBigIntSign.Minus
                    ? Swc4jAstBigIntSign.Minus.getName()
                    : Swc4jAstBigIntSign.NoSign.getName();
            return signString + value;
        });
    }

    @Override
    public Swc4jAstVisitorResponse visit(ISwc4jAstVisitor visitor) {
        return switch (visitor.visitBigInt(this)) {
            case Error -> Swc4jAstVisitorResponse.Error;
            case OkAndBreak -> Swc4jAstVisitorResponse.OkAndContinue;
            default -> super.visit(visitor);
        };
    }
}
